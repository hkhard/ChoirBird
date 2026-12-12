# Cantor: Implementation Plan

Derived from `MusicXML Score Reader - PRD & Test-Driven Development Plan.md` (2026-11-21).
This turns the PRD milestones into ordered, test-first work packages with explicit
dependencies, test names and exit gates. Requirement IDs (LIB-01, PLAY-02, ...) are the
PRD's; work package IDs (WP-x.y) are new.

## 0. Guiding decisions

| Topic | Decision | Reason |
| --- | --- | --- |
| Core language | Rust workspace, edition 2021, MSRV pinned in `rust-toolchain.toml` | PRD section 6 |
| Single source of time | `timeline::Timemap` (unfolded, tempo-resolved) is consumed by audio, cursor, lyrics, vocal | PRD: "the unfolded timemap is the one source of time" |
| Internal time units | Musical time = rational `divisions` ticks normalised to a fixed PPQ (960 per quarter). Real time = `u64` sample frames at the engine rate, seconds only at the edges | Avoids float drift (< 5 ms after 10 min target) |
| Determinism | Every engine (synth, mixer, scheduler) supports offline render to a buffer | Enables audio tests (~8% of suite) without devices |
| Test naming | `<reqid>_<behaviour>`, e.g. `play_02_dal_segno_al_coda_unfolds_in_order` | PRD TDD rule 2 |
| Snapshots | `insta` with JSON (`*.timemap.json`, `*.events.json`, `*.lyrics.json`) | PRD fixtures section |
| Oracle | Verovio CLI/Python run in `tools/oracle` produces expected outputs once, checked in; CI never needs Verovio to run unit tests | Keeps core CI hermetic |
| Errors | `thiserror` per crate, no panics on bad input; fuzz the parser (`cargo fuzz`) | LIB-01 "never a crash" |

## 1. Dependency graph

```mermaid
graph TD
  M0[M0 Foundations + spikes] --> M1[M1 Score core]
  M1 --> M2[M2 Playback + mixer]
  M0 --> M3a[M3a PDF reader + library]
  M1 --> M3b[M3b MusicXML view]
  M2 --> M3c[M3c Cursor, auto-turn, perf mode]
  M3a --> M4[M4 Annotation + sync]
  M3b --> M4
  M1 --> M5a[M5a Lyrics crate]
  M2 --> M5b[M5b Vocal providers + render queue]
  M5a --> M5b
  M3c --> M6[M6 Beta + hardening]
  M4 --> M6
  M5b --> M6
```

Critical path: M0 -> M1 (parser, unfolding, timemap) -> M2 (scheduler, mixer) -> M3c -> M6.
M3a (PDF, library, forScore import) and M5a (lyrics) are off the critical path and can run in parallel
with a second developer from week 3 to 5.

## 2. Crate responsibilities and public API sketch

```
crates/score     Score, Part, Staff, Voice, Measure, Event{Note,Rest,Chord}, Pitch, Lyric,
                 Direction{Tempo,Dynamic,Segno,Coda,Fine,DaCapo,...}, Barline{Repeat,Ending}
                 parse_musicxml(&[u8]) -> Result<Score>, parse_mxl(&[u8]) -> Result<Score>
                 transpose(&Score, semitones) -> Score
crates/timeline  unfold(&Score) -> Vec<MeasureVisit>; TempoMap; Timemap { events: Vec<TimedEvent> }
                 TimedEvent { part, staff, voice, measure_visit, tick_on, tick_off, sec_on, sec_off, pitch, velocity }
crates/audio     Channel{gain_db,pan,mute,solo}; Mixer; resolve_audibility(&[Channel]) -> Vec<bool>;
                 Preset{MyPart,WithoutMe,Balanced,Custom}; Scheduler (sample clock); Synth trait
                 (rustysynth impl); render_offline(&Timemap, &Mixer, sr) -> Vec<f32>; Loop{a,b}; Metronome
crates/lyrics    extract(&Score, part, verse) -> Vec<Phrase>; Phrase{syllables: Vec<Syllable{text, notes, syllabic}>}
crates/vocal     trait VocalProvider { estimate, render(phrase), voices }; adapters; RenderCache (content hash)
crates/library   SQLite schema, metadata, search (FTS5), setlists, backup/restore, forScore import (.4SC/.4SS/.4SB)
app/             Tauri 2 + Svelte; Verovio WASM view; PDF.js / PDFKit plugin; keyring plugin
```

## 3. Milestones as work packages

Each WP lists: tests written first (red), then the build, then done criteria.

### M0 Foundations + spikes (weeks 0 to 3)

| WP | Tests first | Build | Done |
| --- | --- | --- | --- |
| WP-0.1 Workspace | `cargo test` on empty workspace; smoke test per crate | Cargo workspace with 6 crates, `rust-toolchain.toml`, `clippy`/`fmt` config | `cargo test --workspace` green locally |
| WP-0.2 CI | CI job fails if any test fails, if fmt/clippy fail, or coverage < threshold | GitHub Actions: Linux, macOS, Windows core; iOS sim + Android emulator jobs stubbed until app exists | All 5 target jobs exist; core jobs green |
| WP-0.3 Corpus | `fixtures_manifest_lists_existing_files` (every manifest entry exists, has expected outputs) | Collect 40 files: MusicXML unofficial test suite subset (repeats, voltas, tuplets, lyrics, transposing), 10 CPDL SATB, 1 stress score. `fixtures/manifest.toml` with licence per file | 40 files + licences recorded |
| WP-0.4 Oracle | Oracle script is deterministic (run twice, identical output) | `tools/oracle`: Verovio (Python bindings) -> `*.timemap.json`, `*.events.json` (from Verovio MIDI) normalised to our schema | Expected outputs checked in |
| WP-0.5 First red test | `lib_01_parses_hello_world_musicxml` | Minimal parser for that file | Green |
| S1 Verovio WASM in Tauri on iPad | Measure first-page time on a 20-page score | Throwaway Tauri iOS app | Report: first page time, memory, LGPL plan |
| S2 Singing quality | Pitch/onset metric script (pYIN) on 3 English + 3 Swedish pieces | Scripts in `tools/spikes/s2` | **Engine chosen by ear (2026-11-22, `docs/spikes/singing-engines.md`): SoulX-Singer, 16 steps, no CFG (RTF 2.5 on M2 GPU).** Sung lyrics are English only (decision 2026-11-22) |
| S3 ElevenLabs STS on sung guide | Same metric before and after STS | Script | Report: cents error delta; keep or drop hybrid |
| S4 Pencil ink latency in WebView | High-speed video or `PointerEvent` timestamps vs display | Throwaway app | Report answers Q6 (native overlay needed?) |
| S5 forScore formats | Parse each example file without unknown-byte loss (round-trip of container) | Format notes `docs/formats/forscore.md`, prototype parser in `crates/library` | Documented structure of .4SC/.4SS/.4SB |

Blocking inputs from product owner: forScore example files (S5), decisions Q3, Q5, Q6.

### M1 Score core (weeks 3 to 7)

| WP | Tests first | Build | Done |
| --- | --- | --- | --- |
| WP-1.1 Partwise parser | `lib_01_parses_hello_world_musicxml`, `lib_01_parses_every_corpus_file`, `lib_01_invalid_xml_returns_error_not_panic`, fuzz target `parse_musicxml` | quick-xml streaming parser for `score-partwise`: part-list, attributes (divisions, key, time, clef, transpose, staves), note (pitch, unpitched, rest, duration, voice, staff, chord, grace, tie, time-modification, lyric), backup/forward, direction, sound, barline | >= 98% corpus parses |
| WP-1.2 Timewise + MXL | `lib_01_parses_mxl_container`, `lib_01_timewise_equals_partwise_model` | zip + `META-INF/container.xml` rootfile lookup; timewise -> partwise conversion | Green |
| WP-1.3 Model normalisation | `score_divisions_normalised_to_960_ppq` (proptest: any divisions value), `score_backup_forward_assign_voice_offsets` | Normalise ticks, resolve chords, voices per staff (needed for PLAY-05) | Green |
| WP-1.4 Transpose | `view_05_transpose_roundtrip_property` (proptest, n in -24..24), `view_05_transposing_instrument_concert_pitch` | Pitch spelling via line-of-fifths, key signature transpose, `<transpose>` handling | Green |
| WP-1.5 Unfolding | `play_02_simple_repeat`, `play_02_voltas_1_2`, `play_02_da_capo_al_fine`, `play_02_dal_segno_al_coda_unfolds_in_order`, `play_02_nested_and_times_attribute`, property: unfolded duration = sum of visited measure durations | Repeat stack state machine, endings by `number` list, jump directions from `<sound dacapo/dalsegno/tocoda/fine>` and words fallback | 100% navigation fixtures match oracle |
| WP-1.6 Tempo map + timemap | `play_01_timemap_matches_oracle` per fixture (insta), `play_02_tempo_change_mid_measure`, `play_02_meter_change`, `play_02_tuplets_exact_ticks`, `play_02_ties_merge_notes`, `play_02_grace_notes_steal_time`, drift test: 10 min at 7/8 + tempo changes accumulates < 1 sample error | `TempoMap` (tick -> seconds, piecewise), `Timemap` builder, tie merging, grace policy | Gate M1 |

Gate M1: >= 98% corpus parses; timemaps equal oracle on 100% of navigation fixtures; >= 85% line coverage (cargo-llvm-cov) on `score` and `timeline`.

### M2 Playback + mixer (weeks 7 to 11)

| WP | Tests first | Build | Done |
| --- | --- | --- | --- |
| WP-2.1 Event list | `play_01_events_equal_reference_midi` (pitch, onset, duration per fixture) | Timemap -> `MidiEvent` stream per channel | Green on corpus |
| WP-2.2 Channels | `play_05_two_voices_one_staff_are_two_channels`, `play_09_midi_program_respected`, `play_09_soprano_falls_back_to_choir_aahs` | Channel graph keyed by (part, staff, voice); GM program mapping + name heuristics table | Green |
| WP-2.3 Mute/solo/gain | `play_03_solo_mute_truth_table` (table-driven, all 2^n for n<=4 + proptest), `play_03_gain_range_minus_inf_to_plus6`, `play_04_my_part_sets_exact_gains`, `play_04_without_me_mutes_selected`, `play_04_balanced`, `play_04_custom_preset_persists` | Pure mixer maths in `audio::mix`, presets serialisable (serde) | Green |
| WP-2.4 Synth + offline render | `audio_offline_render_is_deterministic`, `play_03_solo_correlation_gt_099` (property), `audio_no_clipping_at_64_parts` | `Synth` trait, rustysynth impl with MuseScore General SF2 (downloaded in CI, not committed if size is an issue), limiter | Green |
| WP-2.5 Scheduler | `play_06_tempo_change_applies_next_beat`, `play_07_loop_wraps_within_one_buffer`, `play_06_count_in_bars`, `perf_03_metronome_jitter_lt_1ms` (offline) | Sample-clock scheduler, lookahead queue, tempo scaling via timemap re-resolution, A-B loop by measure-visit range | Green |
| WP-2.6 Realtime output | Device test: buffer size <= 10 ms on Mac (`cpal`), xrun counter = 0 over 60 s at 64 parts | cpal backend, lock-free command queue (rtrb) from UI to audio thread, position feedback ring for cursor (NFR-02) | NFR-01 met on Mac; iPad measured in M3 |

Gate M2: all PLAY P0 green; NFR-01 latency met on iPad and Mac.

### M3 Reader UI (weeks 9 to 16)

Split in three tracks.

**M3a Library + PDF (from week 9, independent of playback)**

| WP | Tests first | Build |
| --- | --- | --- |
| WP-3.1 Library DB | `lib_03_metadata_survives_restart`, `lib_03_export_import_roundtrip`, `lib_04_search_10k_lt_100ms` (bench), `data_03_restore_identical_hash` | SQLite (rusqlite) schema + migrations, FTS5 over metadata and part names |
| WP-3.2 PDF import/view | `lib_02_500_page_import_lt_3s`, thumbnails lazy (Playwright) | PDF.js in web/desktop, PDFKit plugin on Apple |
| WP-3.3 forScore import | `lib_07_every_example_imports`, `lib_07_annotation_positions_within_2pt`, `lib_07_unknown_fields_preserved`, `lib_08_setlist_order_and_placeholders`, `lib_08_backup_score_count` | Parsers from S5 |
| WP-3.4 Setlists | `set_01_reorder`, `set_01_placeholder_in_performance_mode` | Setlist model + UI |

**M3o OMR: notes from PDFs (promoted from v2, decision 2026-11-21)**

forScore files and PDFs carry no note data, so playback, mixer and sung parts
for a forScore library need optical music recognition. LIB-06 moves from P2 to
P0 for v1. Pipeline: PDF -> Audiveris -> MusicXML -> timemap -> MIDI/audio.
The user corrects recognition errors later (WP-3.13).

| WP | Tests first | Build |
| --- | --- | --- |
| WP-3.11 Pipeline | `lib_06_pdf_to_musicxml_and_midi`, `lib_06_4sc_embedded_pdf_is_recognised`, `lib_06_engine_failure_is_reported_not_panicked` | `crates/omr`: `OmrEngine` trait, Audiveris CLI adapter, `cantor-omr` tool (done) |
| WP-3.12 Scan cleanup | `lib_06_retries_with_cleaned_scan_when_raw_pdf_fails`, `lib_06_empty_result_triggers_cleanup` | 300 DPI render, crop, deblur, threshold, despeckle (Python today in `tools/omr`, port to Rust) |
| WP-3.13 Correction UI | `lib_06_user_edit_survives_reopen`, `lib_06_low_confidence_measures_flagged` | Measure-level review: overlay recognised notes on the PDF, flag measures whose length does not match the time signature, edit pitch/duration |
| WP-3.14 Where OMR runs | `lib_06_remote_engine_contract` (mock server) | Desktop: Audiveris sidecar (85 MB download, ships its own Java runtime). iPad/phone: remote OMR server the user runs (same model as HF voice), or OMR on the desktop app and sync |
| WP-3.15 Measure map | `lib_05_cursor_on_pdf_from_omr_measure_map` | Keep Audiveris staff/measure boxes (`.omr` book) so the play cursor and auto-turn work on the original PDF (LIB-05) |

Measured on the product owner's 12 scanned choral scores (spike S6):

| Result | Scores |
| --- | --- |
| Recognised from the raw PDF | 9 of 12 |
| Recognised after scan cleanup (WP-3.12) | +1 (kunglilje: 665 notes) |
| Recognised page by page (book crashed on a page without music) | +2: Glimmande Nymf (page 3 is verse text), I bröllopsgården (page 1 is a blank/cover scan) |
| Still failing | Supa klockan öfver tolf (old engraving with faint staff lines, 6 notes found, reported as failed instead of a near-empty MIDI) |
| Same notes and onsets as MuseScore's playback of the same MusicXML | Olaf Trygvason 100%, Stad i ljus 100%, Jag och min far 98%, Bacchi 95%, Calypso 92%, Är jag född 91% |
| Island | 99% after repeat unfolding (was 19%) |
| Glimmande Nymf | 100% |
| I bröllopsgården | 36%: the scan has many meter changes (7/8, 5/4, 15/16) that OMR misses, so measure lengths differ from MuseScore's reading; needs the correction UI (WP-3.13) |
| Do you hear what I hear (TTBB, added 2026-11-22) | 18 PDF pages that are iPad screenshots of two-page publisher "PREVIEW" spreads at about 100 DPI, each spread captured twice. Raw: only 2 pages read (40 tenor notes). With `tools/omr/split_spreads.py` (crop screen border, split at the gutter, upscale, background division removes the grey watermark, drop duplicate pages): 141 measures, 4 voices with 240-259 notes each, piano 1797 notes, 332 s. Pitch accuracy not checked against a reference. Lyrics OCR is poor at this resolution: words run together ("doyouseewhat"), about 20 unknown words per voice, sung on "la". Not yet wired into the automatic fallback ladder |

OCR for lyrics and text: Audiveris needs Tesseract `tessdata` (full, not
`tessdata_fast`, it uses the legacy engine). With `swe+eng`, Å/Ä/Ö are read
correctly ("Är jag född"); with English only they become A/a/o.

Full run with `swe+eng` OCR (2026-11-22): 11 of 12 convert, 9 MusicXML files
carry lyrics (30 to 684 syllables each; the two joined page-by-page files have
none yet because the writer does not model lyrics). Against MuseScore: Calypso,
Olaf, Stad i ljus, Är jag född, Glimmande Nymf 100%, Island 99.8%, Bacchi 97%.
Side effects of OCR to handle:
- Misread text becomes chord symbols (`<harmony>`, 37 in "Jag och min far");
  MuseScore plays them, Cantor rightly does not. Strip or ignore them on import.
- Part names become OCR noise (". '1'", "Tent or"): name parts from staff
  position/clef (S/A/T/B) and let the user rename.
- Text recognition changes how Audiveris splits systems into parts (kunglilje
  2 -> 4 parts); the per-part mixer needs a "merge parts" action.

That measures **our MIDI generation** against an independent player. It does
not measure **OMR accuracy** against the printed page; that needs hand-checked
ground truth for a few pieces (WP-3.13 fixtures).

**M3b MusicXML view (after M1)**

| WP | Tests first | Build |
| --- | --- | --- |
| WP-3.5 Engraving | `view_01_golden_png_matches` (pixelmatch tolerance), `view_03_phone_width_ge_2_measures_per_system` | Verovio WASM worker, SVG per page, off UI thread (NFR-03) |
| WP-3.6 Page modes | `view_02_each_mode_one_tap`, `view_02_position_kept_on_rotation` | Single, two-up, half-page, scroll |
| WP-3.7 Part visibility/themes | `view_04_hidden_part_still_plays`, `view_06_contrast_ge_4_5` | Verovio part filter, CSS themes |

**M3c Performance (after M2)**

| WP | Tests first | Build |
| --- | --- | --- |
| WP-3.8 Cursor + auto-turn | `play_08_cursor_highlights_sounding_note`, `play_08_turns_before_last_system_ends` | Verovio `getElementsAtTime`, cursor driven by audio clock ring |
| WP-3.9 Perf mode + pedals | `perf_01_no_annotation_in_performance_mode`, `perf_02_pedal_maps_to_action` (HID simulation) | Lock overlay, key mapping settings |
| WP-3.10 E2E flow | Playwright: import -> open -> turn page -> play -> solo alto | Wiring |

Gate M3: LIB, VIEW, SET, PERF P0 green; 20-page PDF opens in < 1 s on iPad.

### M4 Annotation + sync (weeks 16 to 20)

| WP | Tests first | Build |
| --- | --- | --- |
| WP-4.1 Ink model | `ann_01_undo_100_steps`, `ann_02_layer_visibility_persists`, `ann_03_stamps_scale_with_zoom` | Stroke model (Automerge doc per score), layers, stamps, text |
| WP-4.2 Anchoring | `ann_04_annotation_stays_on_measure_after_reflow` (fixture at 3 widths) | Anchor = (measure id, staff, offset in measure-normalised coords) |
| WP-4.3 Ink latency | Device test `ann_01_ink_latency_lt_20ms` | WebView canvas or native overlay per S4 |
| WP-4.4 Sync + backup | `data_02_two_devices_converge` (CRDT merge property), `data_03_restore_identical_hash`, `data_01_p0_offline` | Folder sync of Automerge changes + SQLite export; backup bundle |
| WP-4.5 Annotated PDF export | `ann_05_annotations_in_exported_pdf` (parse output with lopdf) | PDF writer |

### M5 Sung lyrics (weeks 16 to 25)

**M5a Lyrics (can start after WP-1.6, week 7, with a spare developer)**

| WP | Tests first | Build |
| --- | --- | --- |
| WP-5.1 Extractor | `vox_01_lyric_fixtures_expected_phrases` (insta), property: no syllable on a rest, every `begin` closed by `end`, melisma spans notes until next syllable/extender end | `crates/lyrics` |
| WP-5.2 Timing resolver | `vox_tempo_and_transpose_applied_from_timemap` | Phrase splitting at rests >= 1 beat or breath marks, seconds from timemap |

**M5b Vocal**

| WP | Tests first | Build |
| --- | --- | --- |
| WP-5.3 Provider trait + mock | `vox_03_rendered_track_becomes_mixer_channel`, `vox_06_estimate_requires_confirmation`, `nfr_12_cap_10_minutes` | `VocalProvider` trait, render queue, `MockProvider` |
| WP-5.4 Cache | `vox_07_reopen_uses_cache_no_api_call`, `vox_08_mute_does_not_rerender`, `vox_08_tempo_rerenders_affected_phrases` | Content hash of (phrase, tempo, transpose, voice, provider), files on disk |
| WP-5.5 Keys | `vox_02_key_never_in_logs` (log capture), `vox_02_key_deletable`, `vox_02_validated_with_test_call` (mock) | Keyring plugin, redacting `Secret<String>` type |
| WP-5.6 Adapters | **SoulX-Singer first** (serialiser done in `cantor-vocal::soulx`; runner: Core ML conversion on Mac/iPad, server for phones). DiffSinger (ONNX, with variance model) as fallback if a re-test sounds acceptable; ElevenLabs Music optional. Contract tests per adapter | Core ML / PyTorch runner, HTTP adapters (reqwest) for server engines |
| WP-5.6b Voices | `vox_09_prompt_voice_licence_shown`, `vox_09_consent_required_for_reference_clip` | Ship 3 to 5 prepared SoulX voice prompts recorded under our own licence (S, A, T, B); Core ML conversion at fp16, int8 test for phones |
| WP-5.7 Accuracy nightly | `vox_04_median_pitch_error_lt_50_cents`, onset within one sixteenth | pYIN/CREPE script against live endpoints |
| WP-5.8 Voice choice | `vox_09_consent_required_for_reference_clip`, clip sent only to chosen provider | Settings UI |

### M6 Beta + hardening (weeks 25 to 30)

Accessibility tests (axe in Playwright, VoiceOver labels), `nfr_10_sv_en_localisation_complete`,
2-hour soak `nfr_02_no_drift_gt_5ms`, licence page from `fixtures`/asset manifest (NFR-09),
TestFlight, Play beta, Windows installer.

### P1, P2 and NFRs not covered by a WP above

| Req | Slot | Test first |
| --- | --- | --- |
| LIB-05 (P1) Link PDF + MusicXML | M3c, after WP-3.8 | `lib_05_cursor_on_pdf_with_manual_measure_map` |
| LIB-06 OMR via Audiveris | **P0 for v1** (was P2), see M3o | `lib_06_*` (8 tests) |
| LIB-09 (P2) Export .4SC/.4SS | v2, reuses S5 parser | `lib_09_roundtrip_keeps_annotations` |
| PLAY-10 (P1) Dynamics/articulations | M2, with WP-2.1 | `play_10_pp_lt_mf_lt_ff_velocity`, `play_10_staccato_halves_length` |
| PLAY-11 (P1) Export WAV/M4A | M2, after WP-2.4 (reuses offline render) | `play_11_export_length_within_10ms` |
| PLAY-12 (P1) Background audio, media keys | M3c | Device tests on iOS/Android (lock screen) |
| VOX-05 (P1) ElevenLabs performance mode | M5b, WP-5.6 | `vox_05_labelled_not_score_accurate`, `vox_05_aligned_by_word_timestamps` |
| SET-02 (P1) Setlist bundle | M4, with WP-4.4 | `set_02_bundle_identical_content_hash` |
| PERF-04 (P1) Backing tracks + turn markers | M3c | `perf_04_turn_markers_within_50ms` |
| NFR-04 Memory <= 400 MB | M6 | Device memory probe with 50 MB SF2 + 100-page score |
| NFR-05 Offline | Same as DATA-01 (WP-4.4) | `data_01_p0_offline` |
| NFR-06 Secrets | WP-5.5 | `vox_02_key_never_in_logs`, plus `nfr_06_backup_contains_no_keys` |
| NFR-07 Privacy | M6 | `nfr_07_no_network_without_opt_in` (network capture in E2E) |
| NFR-08 Accessibility | M6 (axe), labels checked from M3 | `nfr_08_all_controls_labelled` |

## 4. Staffing and calendar (2 to 3 developers)

| Weeks | Dev A (core) | Dev B (app) | Dev C (optional, voice) |
| --- | --- | --- | --- |
| 0 to 3 | WP-0.1 to 0.5 | S1, S4 | S2, S3, S5 |
| 3 to 7 | M1 | WP-3.1, 3.3 (forScore import) | WP-5.1 (lyrics) after WP-1.3 |
| 7 to 11 | M2 | WP-3.2, 3.4, 3.5 | WP-5.2, 5.3 |
| 11 to 16 | WP-2.6 iPad, help M3c | M3b, M3c | WP-5.4, 5.5 |
| 16 to 20 | M4 sync/backup core | M4 ink UI | WP-5.6 |
| 20 to 25 | Perf + bugs | Polish | WP-5.7, 5.8 |
| 25 to 30 | M6 | M6 | M6 |

## 5. Traceability

`docs/traceability.md` (generated) maps each requirement ID to its tests. A CI script
(`tools/trace.sh`) greps test names for `<reqid>_` and fails if any P0 requirement has zero
tests (NFR-11: 100% of P0 criteria automated).

## 6. Risks that change the plan

| Trigger | Plan change |
| --- | --- |
| S1: Verovio WASM first page > 1.5 s on iPad | Pre-engrave pages in a worker on import and cache SVG; fallback OSMD |
| S4: WebView ink > 20 ms | Native PencilKit overlay plugin (Q6) |
| S2: Swedish unusable | **Decided 2026-11-22: sung lyrics are English only** for v1; the app shows `cantor_vocal::SUNG_LYRICS_NOTICE` wherever singing is offered and plays non-English parts with instruments. Swedish UI and Swedish lyric display/OCR still ship |
| SoulX-Singer has no Swedish phonemes | Out of scope for v1 (see above). Revisit only if a Swedish-capable engine appears or fine-tuning is funded |
| SoulX is 704 M params (2.8 GB fp32) | Core ML fp16 (~1.4 GB) on M-series iPad/Mac; int8 or server/sync for phones; default 16 steps without CFG measured at RTF 2.5 on M2 |
| S5: forScore format encrypted/opaque | Import embedded PDF + metadata only, warn about annotations |
| OMR quality too low on real choir scans | Ship correction UI (WP-3.13) before playback for PDFs; try a second engine (oemer, or a cloud OMR) behind `OmrEngine`; ask users for born-digital PDFs or MusicXML from the publisher |
| Audiveris (AGPL-3.0) licence | Run as a separate process/server, never linked; legal review in M0 alongside Verovio |
| No Java on iPad | OMR on desktop or a user-run server; iPad gets the MusicXML by sync |
| Corpus < 98% after M1 | Add normalisation pass per exporter before M2 starts |

## 7. Started in this repo (M0)

- [x] Cargo workspace with the PRD crate layout
- [x] `lib_01_parses_hello_world_musicxml` red then green
- [x] CI on a self-hosted macOS arm64 runner (label `cantor`, repo github.com/hkhard/ChoirBird (named Cantor until 2026-11-30)); Linux/Windows/iOS sim/Android jobs still to add (WP-0.2)
- [ ] Corpus collection + Verovio oracle (WP-0.3, WP-0.4)
- [ ] Spikes S1 to S4
- [x] S5 forScore formats: `.4sc` and `.4ss` documented in `docs/formats/forscore.md`; importer in `crates/library/src/forscore.rs` (LIB-07/LIB-08 tests green on synthetic and real samples). Open: annotations, attachments, placeholders, `.4sb` (need more samples)
- [ ] Decisions Q3, Q5, Q6 from the product owner
- [x] S6 OMR: `cantor-omr` turns PDF/.4sc/.4ss into MusicXML + MIDI (Audiveris + scan cleanup); 10 of 12 sample scores converted
- [x] MXL container, ties, tempo, measure lengths, MIDI programs in `cantor-score`; timemap and SMF writer in `cantor-timeline`
- [x] Repeat/volta/D.C./D.S./Coda/Fine unfolding (WP-1.5, 18 PLAY-02 tests), MusicXML writer, page-by-page OMR fallback, Swedish OCR for lyrics: 11 of 12 sample scores produce MIDI (Supa klockan still fails)
  - Fixed 2026-11-24 (*Only You*, arr. HKH), checked against MuseScore's own MIDI export (`scores/only-you-vince-clarke.mid`):
    - A second backward repeat in the same section (`|: 8-10 |1,3,5. 11 :| |2,4,6. 12-19 |1,2,3. 20 :| |4. 21`) went back to bar 13 and looped there. It now returns to the forward sign at bar 8.
    - "To Coda" in the first bar of a volta group (where MuseScore writes it when printed above the volta) is taken after the D.S., before the voltas.
    - A To Coda jumps to the bar after the D.S. when the coda sign is written later than that.
    - Result: 1-6 3-5 7-11 8-10 12-20 8-11 8-10 12-19 21-37 8-10 38-59, 83 bars. Every bar has the same notes as MuseScore's MIDI except notes tied over from the bar before, which MIDI doesn't sound again. Before the fix: 116 bars, 85 of them differed.
    - Same check on the other scores with repeats (MuseScore 4.6.5 MIDI exports): *Que* matches every bar (MuseScore leaves out the final empty bar). *The Anchor Song* showed a third fault: after the D.S., the repeat inside the coda (`|: 43-48 |1. 49-50 :| |2. 51`) wasn't played. Repeats are now only skipped for bars already played before the jump. It matches the `.mscz` export bar for bar (MuseScore leaves out the last two empty bars). Lacrymosa, Christmas Day, Do You Hear, Island: unchanged.
    - Tool: `tools/compare_midi_order.py` with the `bar_pitches` and `unfold` examples of `cantor-timeline`.
    - Note-level check of the real playback output (the app's timemap written as MIDI by `to_midi`) against MuseScore: *Only You* 1561 of 1561 notes in the same bars, 0 bars differ. *Que* and *The Anchor Song* have the same bars and order. A tie on the same pitch in two voices at once was struck again in one voice (33 and 13 extra notes); ties are now tracked per staff and voice (`play_01_same_pitch_tied_in_two_voices_sounds_once_per_voice`). Left: 4 and 2 extra notes, in bars where the file has no tie (Que bar 32: C3 written in voices 5 and 6, which MuseScore merges as a unison) or in the trailing bars; and MuseScore drops one F#4 in Que bar 1. Not chased further.
    - Note lengths too (2026-11-25, `durcmp2.py`-style check: onset, pitch and sounding length per key, modelling one synth voice per key): *Only You* 1452 of 1452 sounding notes have MuseScore's length. One fix: a tie into a volta that is skipped on this pass (bar 19 → 21 on the 4th time) was cut at the bar line; it now sounds its written length (`play_01_tie_into_a_skipped_volta_is_held_its_written_length`). Lacrymosa, Que and The Anchor Song are unchanged by it. Checked at the audio engine too: the app's `cantor_audio::Engine` with the app's channel plan, recording every note on and off the synth receives, gives 1452 onsets equal to the reference and 0 eighth-beat slices of sounding time differing per pitch.
    - The arcs in the coda (bars 51-59) are **slurs**, not ties: notes of the same pitch under a slur (E5 "da-ah", G4 into the last chord). MuseScore and the user's reference MIDI strike them again.
    - **Product owner rule (2026-11-25): any arc between two notes is played as written by a singer.** Same pitch: one held note, whether the arc is a tie or a slur (even with a new syllable). Different pitches: bound together, each note its full length (no gap). Implemented in the timemap (`slur_start`/`slur_stop` on `Event`; a note under a slur that follows the same pitch in the same staff and voice with no gap extends it). A rest or a jump (repeat, volta, D.S.) ends a slur left open. Tests: `play_01_slur_between_same_pitches_is_one_held_note`, `play_01_slur_over_different_pitches_plays_each_note_full_length`, `play_01_repeated_pitch_without_arc_or_after_a_rest_is_struck_again`. Effect: *Only You* 1561 → 1520 struck notes (41 same-pitch slurs now held; at the audio engine the last chord's G4 and E5 are struck once and held into the fermata). *Que* 1 note held. Lacrymosa and *The Anchor Song* unchanged. This deliberately differs from MuseScore, which strikes same-pitch slurs again. Checked at the audio engine against the user's MuseScore MIDI: sounding time per pitch identical (0 eighth-beat slices differ); 35 attacks fewer, and they are exactly the 35 same-pitch slur endings written in the score, each continuing a note already sounding; no new or moved attack.
    - Not checked: listening on a device.
- [x] Lyrics (VOX-01): `<lyric>` verse/syllabic/extend in the model and writer; `cantor-lyrics::extract` gives timed phrases per part/voice/verse (melismas, ties, repeats sing the next verse); runs on the OCR'd sample scores
- [x] SoulX-Singer spike (`docs/spikes/soulx-singer.md`): fits English score mode; no Swedish; CUDA server. `cantor-vocal::soulx` serialises phrases to its target metadata (contract tests)
- [x] Engine choice (`docs/spikes/singing-engines.md`): SoulX-Singer by ear; measured RTF 1.1 on M2 at 8 steps without CFG (13 cents); DiffSinger kept as fallback; NNSVS dropped
- [x] Render defaults by ear: 16 steps, no CFG (`cantor_vocal::soulx::RenderSettings`); sung lyrics English only with in-app notice (`cantor_vocal::SUNG_LYRICS_NOTICE`)
- [x] English phonemizer (VOX-04): bundled CMUdict, elisions, compounds, OCR typo repair (rn/m, n/ri, r/i, ... used only when exactly one word fits); unknown words are sung on "la" and listed, not fatal
- [x] Lyric extraction for OCR'd through-composed songs: `extract_merged` takes any lyric line where line 1 is missing; role cues ("Female:", "Children:") are not sung; a held syllable ends at a phrase break
- [x] First full part sung end to end (2026-11-22): Christmas Day, voice part, 114 s, `sing_prepare` -> `tools/soulx/render.py` (SoulX, 16 steps, no CFG, English example prompt, MPS). `tools/soulx/pitch_check.py`: 249 notes, 99% voiced, median error 19 cents, 80% within 50 cents (VOX-04 target < 50 cents median: met), 3% octave errors, mean offset -3 cents. `auto_shift` is now off: the part sounds at written pitch. Mixed with the MIDI (GeneralUser GS soundfont) for listening. Not verified: diction and how it sounds (needs your ears); lyric correctness is limited by OCR (some lines repeat words such as "Christ Christ"). Speed: RTF 4.9 plus 3 min model load, because the machine was swapping (9 GB swap used); the earlier clean benchmark was RTF 2.5
- [ ] Singing parked (2026-11-22, product owner: "barely passable"). Kept: lyrics extraction, English G2P, SoulX tools. Later: Core ML conversion spike, VocalProvider trait + render cache (VOX-06/07), own voice prompts per S/A/T/B (WP-5.6b)
- [x] Voice instruments (PLAY-05/09, `cantor_timeline::channels`): one mixer channel per sung line; voices sharing a staff split, stray OMR voices (< 40% of the busiest voice or < 4 notes) merged into the nearest line; role from part name (incl. Swedish and OCR noise like "TenorZ", "Bas 1"), else from the score title ("TTBB", "Manskör", "SSA", "SATB"), else from the pitch range of the whole choir. Distinct timbre per line, different instrument families for neighbours: S Flute/Oboe, A Clarinet/Alto Sax, T Trumpet/French Horn, B Cello/Bassoon, more divisi lines get further related instruments; every channel's program is unique. Lines panned -0.4..+0.4, top voice left. Checked on all 12 samples: SATB, TTBB and divisi scores come out right; "Jag och min far" has 7 lines (OCR part names) and "kunglilje" 9 lines (two systems read as separate parts), not fixed
- [x] Playback engine (M2 core, `cantor-audio`): `Engine<S: Synth>` plays the timemap with notes on their exact sample frame for any buffer size, rustysynth + GeneralUser GS (bundled, licence allows redistribution); mixer with -inf..+6 dB, pan, mute/solo (mute wins, several solos add), presets My part (others -12 dB) / Without me / Balanced (PLAY-03/04), seek with all-notes-off, tempo 25-200% without pitch change (PLAY-06). Renders 220-270x realtime on the Mac. 10 tests (8 with a recording fake synth, 1 rendering real audio). Not yet: count-in, metronome, A-B loop, dynamics
- [x] Demo iPad app (`app/`, Tauri 2 + Svelte 5 + Verovio 6 WASM): library of the converted sample scores, engraved score (Verovio) with the playing measure highlighted and automatic page turn, tap a measure to play from there, side tap zones / arrow keys to turn pages, transport (play/pause, to start, scrub, tempo, follow toggle), mixer per channel with role colours and instrument names, My part / Without me / Balance, choir type override (Auto/Blandad/Manskör/Damkör). Audio in Rust (cpal), AVAudioSession Playback so it sounds with the silent switch on, background audio mode. iPad-only target, team 33ZQ6Q226L, bundle id `se.nikielhard.cantor`. `tools/ipad.sh sim|device`. Verified on the iPad Pro 13" simulator by screenshot: library, Olaf Trygvason playing with the cursor on the right measure at 0:20, TTBB detected as Manskör. Signed device IPA built (provisioning includes Tinas iPad). Not verified: sound on a real iPad (the iPad was offline), audio latency, Apple Pencil, performance with large scores on the iPad mini. Known gaps: the scores are OMR output, so wrong notes/lyrics from OCR are visible; no PDF view yet; no file import yet (scores are bundled)
- [x] Original PDF view (LIB-05, 2026-11-22, after product owner feedback that the redrawn OMR notation showed misread notes and text as if they were the score): the app shows the original PDF page (pdf.js) and draws the playing measure as a box from the Audiveris measure map (`cantor_omr::measure_map`: `<stack left right>` per `<system>`, y-range from barline bounds, courtesy stacks skipped, split by movement, page-by-page and cleaned fallbacks). Tap a measure on the page to play from there; Original/Notbild toggle. Map equals the MusicXML measure count on 10 of 13 scores (Bacchi, Christmas Day, Calypso, Glimmande Nymf, Island, Jag och min far, Olaf, Stad i ljus, kunglilje, Är jag född); no box for Do you hear (screenshot spreads), I bröllopsgården (page books split into movements), Supa klockan (not converted): those show the PDF without a cursor and say so. OCR text filter (LIB-06): dynamics, URLs, credits, specks and verse numbers are not lyrics, OCR chord symbols removed, in both singing and the notation view; files from notation programs untouched. Clean MusicXML (MuseScore "Que? Status Quo medley", TTT/TTBB) plays with 6 lines: parts named "T1 T2 B1 B2" with the MuseScore default Piano instrument are now treated as voices, the lead part is labelled "(solo)". Verified in the iPad simulator by screenshot (Olaf PDF page with box on the right bar at 0:16, medley notation with 6 channels); installed and launched on the iPad mini. Not verified on the device: sound, PDF rendering speed
- [x] PDF measure maps for the remaining scores (LIB-05, 2026-11-22): 12 of 13 scores now have a map equal to the MusicXML measure count (`cargo run -p cantor-omr --example check_pdf_maps -- scores/out/pdf scores/out`); the 10 earlier maps are byte-identical. `split_spreads.py` and `clean_scan.py` write a `<image>.pages.json` crop sidecar (source PDF page + crop rectangle per image) and `measure_map::uncrop` maps boxes from the processed images back to the PDF the app shows; `export_movement` picks the movement an Audiveris export holds (`.mvtK`, `.mvtnull` = last). Do you hear: Audiveris re-run on the split spreads into `.omr/split/` (same MusicXML as before), 141 boxes from movement 2 on PDF pages 1, 3, ..., 17 (even pages are repeated screenshots). I bröllopsgården: 80 boxes from the cleaned page books, each page's exported movement (pages 2 and 4 hold several movements; the `.mvtnull` export is the last one), in the join order of the MusicXML; page 1 has no music. Both checked by drawing the boxes on rendered PDF pages: boxes sit on the right bars, numbered in order. Supa klockan: no map, still no MusicXML. Two more tries (rejoining the dashed staff lines of the old photocopy, at 300 and 450 DPI) found staves but 0 and 5 pitches; stopped there (bad scan, needs manual entry). Not verified in the app on the iPad
- [x] Playback features (2026-11-22): PLAY-06 metronome click (GM wood blocks, accent on one, compound meters counted in dotted beats) and one-bar count-in at the current tempo; PLAY-07 A-B loop over written bars, wrapping on the exact sample frame with notes released; PLAY-10 dynamics to velocity per staff (marks and `<sound dynamics>`), staccato 50% / staccatissimo 25% length, accents louder; swing (`<sound><swing>` ratio kept, bare "Swing" = triplet 2:1, "Straight" ends it, 16th swing). App: Slinga (tap first and last bar), Klick, Inräkning. 150 tests
- [x] Share sheet / Open in (LIB-01/02/07): the iOS app declares MusicXML (`com.recordare.musicxml`, `com.recordare.musicxml.uncompressed`), forScore (`com.forScore.4sc`, `com.forScore.4ss`, identifiers from forScore's developer page) and PDF as viewer document types, so Cantor appears in "Open in…"/share for these files from Files, Mail, AirDrop, forScore and others. Received files land in Documents/Inbox; Cantor imports them into the user library (Documents, also visible in the Files app as "On My iPad > Cantor"; .4sc/.4ss unpacked to their PDFs; names made safe, never overwritten; originals moved to Documents/.imported) and opens a single shared score directly. Importera button uses the system file picker. PDF-only scores (forScore files) are readable without sound. Verified in the iPad mini simulator by handing the app file URLs the way iOS does (`simctl openurl`): a .4sc opened as its PDF page, an .mxl opened ready to play. Not verified: the real share sheet from another app on the device (needs your hands), large .4ss setlists
- [x] Feature pass towards the full PRD (2026-11-22). Core crates, tested:
  - `cantor-library::store` (LIB-03 metadata, LIB-04 search over 10,000 items under 100 ms in release, SET-01 setlists with placeholders, PLAY-04 custom presets, per-score settings, LIB-08 setlist from a forScore .4ss; JSON store with atomic save and a backup on corrupt files).
  - `cantor-library::bundle` (SET-02 `.cantorset`: scores, annotations, metadata and mixes, sha256 content hash identical after a round trip, tampered files rejected).
  - `forscore::write_4sc/write_4ss` (LIB-09). These round-trip through our own parser only. Whether forScore opens them is not verified.
  - `cantor-score` transpose (VIEW-05: key respelled, fewer accidentals).
  - `cantor-annotations` (ANN-01..05: page and measure anchors, ink, highlighter, text, stamps, shapes, raster layers, layers, undo 200, eraser, SVG, annotated PDF via lopdf).
  - `cantor-audio` pitch pipe (PERF-03: starting note per part or all, also while paused).
  - 194 tests in total.
- [x] App wiring, same day:
  - **Library:** search, a metadata editor ("Info"), setlist tabs (create, add, reorder, remove, delete, "Spela listan", ◀ ▶ between pieces in the reader, missing scores shown as placeholders) and About with licences and a language switch.
  - **Reader ("•••" menu):** Framförande, choir type, transpose ±12 (sound and notation), parts shown in the notation (VIEW-04, sound unaffected), page modes (VIEW-02: single, two pages in landscape, half-page turn, continuous scroll) and Pedal.
  - **Remembered per score:** mixer, my part, tempo, view, choir, transposition, hidden parts and saved mixes.
  - **Annotations on the original page:** pen with Pencil pressure, highlighter, eraser, text, 13 stamps, colours, layers with show/hide, and undo/redo. Saved per score in Documents/Annotations.
  - **Pitch pipe:** "♪ Tonen" plays all parts as a chord, and ♪ on each mixer strip plays that part.
  - **Lock screen, Control Centre and AirPods (PLAY-12):** play, pause, toggle, and the title and position on the lock screen (MediaPlayer framework).
  - **Share:** "Exportera" adds a PDF with annotations and a forScore .4sc. Setlists share as a Cantor bundle or a forScore .4ss. `.cantorset` is registered as Cantor's own file type and is imported from the share sheet, Files or Importera.
  - **NFR-10:** the whole UI is in Swedish and English and follows the device language.
  - **NFR-08:** all new controls have labels. Not audited with VoiceOver.
  - `prompt()`/`confirm()` were replaced by in-app dialogs, because the iOS WebView may not show native ones.
- Fixes found while testing:
  - Scanned PDFs (JBIG2 images) showed blank pages because pdf.js could not load its wasm decoders. They are now served and bundled.
  - Notation for parts without a clef (some converted files) sat on ledger lines. A clef is now chosen from the part's range.
  - The highlighter in exported PDFs looked beaded. It is now drawn as one path.
- How it was verified:
  - `tools/ui_harness/run.sh` runs the real UI in WebKit at iPad mini size (744x1133) with the Rust backend mocked. 13 scenarios pass with no page errors: search, metadata, setlists, setlist navigation, pitch pipe, custom mix, four page modes, annotate (stroke, stamp, undo, layer hide), transpose, hide part, settings restored on reopen, performance mode and Swedish.
  - The backend commands were checked with the iOS build (simulator and device targets compile and link).
  - An annotated real PDF was rendered with macOS's PDF engine (Preview's): ink, highlighter, Swedish text and stamps are visible.
- Product owner tried the build on the iPad mini (2026-11-22): "all works as expected". That covers the features in normal use; the specific items below were not checked one by one.
- Not verified separately:
  - Apple Pencil feel and latency on the iPad.
  - Lock-screen controls and AirPods on a device.
  - The share sheets on a device.
  - forScore opening our .4sc/.4ss.
  - VoiceOver.
  - Two-up page mode in a real landscape rotation (only its layout logic was exercised).
  - Annotations are page-anchored in the UI. Measure anchors exist in the crate but are not used by the app yet (ANN-04 re-layout applies to notation, which has no ink UI).

- [x] Notes on the notation that follow their bar (ANN-04, 2026-11-22).
  - Marks drawn on the notation, and on a PDF page that has a measure map, are anchored to the bar under the pen. They are stored in bar units: x by the bar's width, y and sizes by its height.
  - When the notation is laid out again (rotation, mixer shown, part hidden, transposed), a mark stays on its bar and stretches with it. The same mark shows on the original page and on the notation. Marks on PDFs without a map stay page-anchored and show only on the PDF.
  - The eraser works on bar-anchored ink. `RemoveMany` removes them as one undo step.
  - The exported PDF draws bar-anchored marks through the measure map (`annotate_pdf_with_layout`).
  - Crate tests: `ann_04_measure_items` (4).
  - Harness test: draw on bar 3 of the notation, open the mixer so the notation reflows, and the stroke's centre is still inside bar 3 (width 32 to 27 px). Then erase it, undo, and see it on bar 3 of the original page (screenshot checked).
- [x] Accessibility (NFR-08, 2026-11-22).
  - `tools/ui_harness/a11y.js` runs axe-core with the WCAG 2.0/2.1/2.2 A and AA rules. It covers 12 screens (library, Info, About, setlist, dialog, PDF reader, "•••", mixer with the export menu, annotation tools, notation, PDF only, performance) in light, dark and sepia, in Swedish and English.
  - Findings went from 193 to 0.
  - **Fixes:**
    - Contrast fixed in the skin tokens:
      - light accent #C77A12 to #A9620A (white text 4.7:1)
      - muted text at 4.5:1 or better in light and sepia
      - text on accent uses the skin's accent ink (dark mode had white on amber at 2:1)
      - solid menus over the score
    - Names for icon buttons (mixer, "•••", page image, notation region).
    - On/off state announced (`aria-pressed`/`aria-expanded`) for tools, view, M/S, loop, click and count-in.
    - Spoken names for the stamps (∨ is announced as "Andning / breath").
    - The setlist tabs fixed: the tab list no longer contains a plain button.
    - Rating stars are 32 px.
    - Pinch zoom is allowed again.
    - Keyboard focus is always visible.
    - Reduced motion turns transitions off.
  - **Dynamic Type:** UI text is in rem and follows the iOS text size (`-apple-system-body`). About has a text size choice from 90% to 200%. At 200% nothing runs off screen at iPad mini size (checked).
  - **Keyboard:** Tab reaches the library controls with visible focus, Space plays in the reader, and the arrow keys turn pages.
  - **CI:** a new `ui` job runs the feature scenarios and the audit on the self-hosted runner. Screenshots stay on the runner because they show private scores.
- [x] Bug found while checking the maps: turning the PDF page by tap or pedal while paused snapped back to the playing bar's page. The page-following now reacts only when the playing bar changes. A harness scenario fails on the old code and passes on the new.
- Not verified:
  - Real VoiceOver on the iPad. axe checks the markup WKWebView exposes, not how VoiceOver reads it.
  - Dynamic Type at the largest accessibility sizes on the device.
  - Pencil drawing on the notation on the device.
- [x] Measured checks for timing, load and coverage (PERF-03, PLAY-06/07/08, NFR-01/02/11, LIB-02, 2026-11-22).
  - **NFR-03 frame rate and start-up on the iPad mini (A17 Pro, 60 Hz display), 2026-11-25:** the App Store-like build (release, `HOMR=1`) launched three times cold with `CHOIRBIRD_PERF_SELFTEST=1`. The UI then drives itself (`app/ui/src/lib/perfrun.ts`, harness step `nfr_03 device perf self-test runs end to end and reports every measurement`) and times every frame with `requestAnimationFrame`; results in `Documents/.perf.log`. Three runs, all close:

    | What | Result (3 cold launches) | NFR-03 |
    |---|---|---|
    | Launch (Rust start) to library | 326-332 ms | - |
    | Library scroll, down and back | 60.0-60.4 fps, p95 17 ms, 0 dropped frames | 60 fps: met |
    | Open Lacrymosa to first page shown | 846-940 ms | first page < 1.5 s: met |
    | Page turn by tap (8 turns) | 59.1-59.6 fps, p95 18-19 ms, max 34-38 ms, 6-7 dropped | about 1 frame per turn |
    | Page turn by swipe, the book curl (4 turns) | 59.7 fps, p95 17 ms, max 34 ms, 4 dropped | about 1 frame per turn |
    | Mixer scroll | 60.2-60.4 fps, p95 17 ms, 0 dropped | 60 fps: met |
    | Memory | 46 MB at the library, 90 MB while opening, 54 MB reading | - |

    - Scrolling (library, mixer) holds 60 fps with no dropped frame. The curl itself animates at 60 fps: the one late frame per turn (34 ms, i.e. one 60 Hz frame missed) comes when the new page's full-size canvas is swapped in at the end (`PdfPage.svelte` copies the off-screen render onto the visible canvas on the main thread). Hardly visible at 60 Hz; would be the thing to fix first for 120 Hz iPads (pre-render the next page, or swap with `transferControlToOffscreen`/`ImageBitmap`).
    - Opening a piece has 2-3 long frames (210-290 ms) while pdf.js loads the document and renders the first page and the score is parsed; once per open, within the 1.5 s budget.
    - Not measured: a finger (the swipe is synthetic pointer events, the same path the touch takes), a 100-page score, notation (Verovio) page turns, Dark/Sepia recolouring cost, iPhone, 120 Hz iPads; time from tapping the icon to the Rust start (iOS loading the binary).
    - **Fixed the same evening:** PDF pages are now drawn ahead and kept (`app/ui/src/lib/pagecache.ts`): while a page is on screen the next and previous pages render at the size the current mode shows them (idle time), and up to 8 finished pages are kept; a turn only copies a bitmap. Harness step `nfr_03 the next PDF page is drawn ahead: a page turn renders nothing new` fails on the old code ("turn rendered a page") and passes now; skins still ≥ 7:1, a11y 0. **Re-measured on the iPad mini, 3 cold launches:** page turn by swipe (curl) **60.0 fps, 0 dropped frames** in all three runs (max frame 18-19 ms, was 34 ms); page turn by tap 60.0-60.1 fps, 1-2 dropped frames in 8 turns (was 6-7; which turn it is was not traced: probably one whose page was not drawn ahead yet, since the tap test turns every 0.45 s); library and mixer scroll 60 fps, 0 dropped; open to first page 829-944 ms (unchanged). the cache holds up to 8 page bitmaps (1344 × 1897 pixels, about 10 MB each, on the iPad mini in portrait); the 54 MB footprint reading did not change, so not all are kept in the measured footprint or they were not all filled in the run.
    - **LIB-04 back to the library keeps its place (2026-11-26):** coming back from a score used to show the library at the top. Now the list position is remembered when a score is opened and put back on return (`Library.svelte`). Harness step `lib_04 back from a score returns to the same place in the library` fails on the old code ("back at 0, was 881") and passes. The device self-test got a new measurement, `perf library back`: scroll the library down, open a piece in view, go back, watch 2 s. **First device run found the browser fix was not enough:** on the iPad mini the list landed at 527 instead of 900, every time (3 of 3): it was put back while the list was still shorter and WebKit clamped it, and the restore stopped once it had reached the position once. The restore now holds the place for 1.5 s (until the user touches or scrolls). **Re-measured, iPad mini, 3 cold launches:** was 900, at 900 after 2 s in all three runs, in place 139-193 ms after tapping back (10-11 frames dropped while the library is rebuilt, the same cost as before the fix). In the same runs: library and mixer scroll 60 fps 0 dropped, curl turns 60.0 fps 0 dropped, tap turns 0-1 dropped in 8, open to first page 809-845 ms. Not verified: a long real library with many setlists, the iPhone.
  - **LIB-11 home screen layouts (2026-11-26, product owner request):** a Tabs / Lists / Columns switch above the library, kept per device. **Lists:** setlists as rows with a count and an arrow; tapping opens the list (or All scores) with a back button. **Columns:** scores on the left and setlists on the right, each column scrolls on its own; drag a score onto a list (long press, or at once in edit mode) and it is added at the end, while the dragged card floats above both columns (a copy on `<body>`, `copyOut` in `lib/reorder.ts`: transforms only, no layout reads during the drag) and the scores keep their order. In landscape (≥ 1000 pt wide) the open list's content is a third column and also takes drops. A phone is not offered Columns and shows Lists. The open list and each column's scroll position survive opening a score. Tests: `lib_11 lists layout…`, `lib_11 columns layout (portrait)…` (drag 60 fps, 0 frames over 25 ms), `lib_11 columns layout (landscape)…` (drop on the content, back from a score, phone); all failed before; full harness 59 ok, skins ≥ 7:1, a11y 0 with the two new library screens in every skin and language. **Fixed after the product owner's first try (same day):** drops on a list were missed because starting a drag turns on edit mode, which showed the sort bar and moved the columns down under the finger (targets measured before it); now the sort buttons sit on the top row, which keeps its height, and targets are measured again after the lift. In portrait the three columns now sit side by side with two on screen: tapping a list, or holding a dragged score over a list for 0.6 s, slides the view left so the list's content shows beside the lists, and a drop goes where the accent line shows (between items). In the columns a drag always starts with a long press (also in edit mode), so a swipe on a card scrolls the column. Tests added: `lib_11 columns (portrait): hold a score over a list opens it beside; drop between two items puts it there`, `lib_11 columns in edit mode: the song column still scrolls with a swipe`; full harness 61 ok, skins ≥ 7:1, a11y 0. **Second round (product owner):** swipe right on the columns goes back to the scores (the row follows the finger, past a third or a flick it goes, else it springs back), swipe left reopens the last list; ‹ Setlists stays. Portrait widths 60 / 40 (scores | lists, lists | content). The song column has compact cards: the whole title wraps, composer and badges on one line below, and one ⋯ in the card's lower right corner with Add to list, Info and Delete. Tests: `lib_11 columns (portrait): whole titles…` (no title clipped or under a button, ⋯ inside the card corner, menu adds and opens Info), `lib_11 columns (portrait): swipe right goes back…`; full harness 63 ok, skins ≥ 7:1, a11y 0. Not verified: on the iPad with a finger (drag feel, long press inside a scrolling column), VoiceOver (dragging has no VoiceOver alternative here; the ＋ button on each card still adds to a list), a library of hundreds of scores.
  - **NFR-02 2-hour soak on the iPad mini (A17 Pro), 2026-11-25 18:45-20:45:** the App Store-like build (release config, `HOMR=1`) launched with `CHOIRBIRD_SOAK_SELFTEST=0:mozart-lacrymosa-from-requiem-satb-with-piano:120`: it opens the bundled Lacrymosa through the real `open_score` command, plays it on repeat on the speaker (48 kHz, 5 channels, 180.7 s per play), and logs once a minute to `Documents/soak.log` the wall clock against the audio clock (output frames the device pulled through the engine, `Engine::frames_rendered`, test `nfr_02_frames_rendered_counts_every_output_frame_playing_or_not`) and the memory footprint.
    - **Result:** 120 minutes, 40 plays, playing every minute. Final: wall 7200.106 s, audio 7200.107 s, **1.1 ms apart after 2 hours (0.15 ppm)**. Per-minute readings range −19.3 to +2.5 ms (mean −9.6 ms) with no trend (first 10 minutes mean −10.4 ms, last 10 −9.7 ms): that spread is the 250 ms sampling tick against audio buffers, not drift. **Memory 55 MB at every minute** (89 MB right after opening, before the first minute), so no growth.
    - Meaning: the audio clock and the wall clock agree to within one buffer over 2 hours, and the score position (derived only from rendered frames, NFR-02) cannot drift from the sound. The cursor follows the same position.
    - Not covered: the screen was on with the app in front (no background/lock-screen run), no UI interaction during the run, one score; Bluetooth output and an iPhone not tried. To repeat: `xcrun devicectl device process launch --device <UDID> --terminate-existing --environment-variables '{"CHOIRBIRD_SOAK_SELFTEST":"0:mozart-lacrymosa-from-requiem-satb-with-piano:120"}' se.nikielhard.choirbird`, then copy `Documents/soak.log` off the device.
  - **PERF-03 metronome jitter:** `crates/audio/tests/perf_03_nfr_02_clock.rs`. A recording synth at 48 kHz with random block sizes (64 to 1024 frames). The score is 3/4 at 97 bpm, then 131 bpm from bar 9, so beats fall between frames. All 48 clicks land on exactly the frame computed from the beat time: 0 frames of jitter (< 1 ms is 48 frames). This holds for 4 block-size seeds and at tempo scale 0.73.
  - **PLAY-06 tempo change mid-playback:** 15 cases (5 change points × 3 tempo pairs). The change points are mid-beat, on a beat frame, ±1 frame and in the faster section. No click is lost or doubled, the accent pattern is kept, and clicks after the change are spaced at the new tempo.
  - **PLAY-07 loop wrap:** a loop over bars 3 to 10 that crosses the tempo change, with random blocks. Each pass starts exactly `round(B − A)` frames after the last. Every beat keeps its offset across 5 passes: 0 frames of jitter.
  - **NFR-02:** `position()` equals rendered frames / sample rate × tempo (to 1e-9 s) after random render sizes. It does not move with wall time. Note-on frames are the same for any block size.
  - **NFR-01:** `crates/audio/tests/nfr_01_sixty_four_parts.rs`. A generated 64-part score (eighth notes in every part) plays through the real `SoundFontSynth` (GeneralUser GS) for 10 s in 128-frame blocks (budget 2.67 ms). Release on this Mac, 3 runs: mean 0.08 to 0.10 ms per block, p99 0.12 to 0.27 ms, realtime factor 28 to 32×. Under heavy machine load it was 14 to 17× with a few preempted blocks up to 12 ms. Release asserts realtime factor ≥ 2, p99 < half the budget, and ≤ 1% of blocks over half the budget. Debug: about 1.9× realtime, with only a loose ≥ 0.25× bound. The iPad A14 check is still manual.
  - **PLAY-08 (core side):** `crates/timeline/tests/play_08_cursor.rs`. The score has a pickup, a repeat, voltas, meter and tempo changes, and 2 parts. Looking up each note onset (in seconds) in the measure start times gives the written measure the note belongs to. The cursor moves on exactly at each barline.
  - **LIB-02:** `crates/library/tests/lib_02_large_pdf.rs`. A generated, structurally valid 500-page PDF (9.7 MB) is imported and listed in 4 to 48 ms (limit 3 s). Thumbnails are lazy and not timed.
  - **NFR-11 line coverage:** `cargo llvm-cov --workspace`, debug, all tests including the new ones.
    - Total: 87.5% lines.
    - Per crate: audio 94.6%, timeline 94.4%, vocal 94.9%, library 90.3% (this includes `backup.rs`, which was in progress), score 89.4%, lyrics 89.3%.
    - **Under 85%:**
      - annotations 82.9% (`pdf.rs` 80.7%)
      - omr 65.2% (71.6% without the `main.rs` CLI, which is 0%; the Audiveris-driven paths only run with `CANTOR_AUDIVERIS`)
    - Files under 85% inside crates that pass: `score/write.rs` 80.5%, `score/dom.rs` 81.7%, `library/import.rs` 80.9%.
    - **Update, same day:** with `ann_05_pdf_kinds` (every item kind, all four rotations, inherited page boxes) and `lib_06_process` (Audiveris, the cleaner and the `cantor-omr` CLI driven by stand-in scripts), every core crate is at least 89%: annotations 91.8%, audio 94.6%, library 90.3%, lyrics 89.3%, omr 89.6%, score 89.4%, timeline 94.5%, vocal 94.9%. Workspace total 91.5%. CI now fails if any core crate drops under 85% (`tools/coverage.sh`).
- [x] Closing P0 gaps (2026-11-22).
  - **DATA-03 backup and restore:**
    - **The file:** `cantor_library::backup` writes one `.cantorbackup` file with the whole library: scores, PDFs, measure maps, `library.json` (metadata, setlists, settings, mixes), annotations and the kept forScore originals. Exports, the inbox and waiting backups are left out.
    - **Integrity:** a sha256 manifest and a library hash.
    - **Restore:** checks every file before changing anything, then moves the current library into `.before-restore-<time>/` (nothing is deleted).
    - **Tests:** `data_03_backup` (5 tests) covers the identical hash after restore, exports excluded, the old library kept, tampered or corrupt files rejected with the library untouched, and paths that cannot escape the library.
    - **In the app:** About has "Säkerhetskopiera nu" (share sheet) and "Återställ från fil". A `.cantorbackup` received through Files, AirDrop or "Open in" waits in Documents/Backups, and the library screen asks before restoring it. `.cantorbackup` is registered as Cantor's own file type.
  - **DATA-01 / NFR-05 offline, NFR-07 no network:** the UI harness blocks every request that is not the local app and fails if any is made. All feature scenarios pass with nothing leaving the device. Cantor's own Rust code makes no network calls. Tauri itself links an HTTP library (reqwest) for features Cantor does not use. A check with the network off on the iPad is still to do.
  - **Traceability:** `tools/trace.sh` now also counts the UI acceptance steps, which are named by requirement (`perf_01 …`, `view_02 …`). New PRD-named checks:
    - PERF-01: performance mode hides the ink tools, a stroke adds nothing, and the turn zones are at least a third of the width and turn the page.
    - PERF-02: a pedal key set to "Inget" no longer turns pages, and the mapping is saved.
    - SET-02 and LIB-09: sharing a setlist.
    - VIEW-01: a golden engraving of a public fixture (`fixtures/musicxml/satb_chorale_24.musicxml`), checked by structure and by a PNG compared within 0.5% of pixels.
    - VIEW-03: at phone width (390 px) every system shows 6 to 9 bars.
    - VIEW-06: the dark and sepia themes have no contrast violations.
    - PLAY-12: status is polled while playing, which feeds the lock-screen card.
    - Tests renamed to their ids: `lib_09_…` and `set_02_…`.
    - Result: every P0 has an automated test except the three parked singing requirements (VOX-02, VOX-06, VOX-07).
  - **forScore extras:** what Cantor still needs and why is in `docs/forscore-samples-needed.md`: text and stamp annotations, bookmarks, links, attachments, metadata, setlist placeholders and start pages, and `.4sb` backups. Imported `.4sc` and `.4ss` files are now kept unchanged in a hidden `.forscore/` folder, so a later version can import those fields without the user exporting again (`lib_07_original_forscore_file_kept_next_to_the_pdf`).
  - **Bug found:** the annotation toolbar covered the "•••" menu, so "Framförande" could not be tapped while annotating. Fixed.
  - **Measured on the iPad mini (A17 Pro, 2026-11-22):** a `perf_mark` probe writes to Documents/.perf.log, which is not backed up. "Do you hear" (13 engraved pages, 139 bars, the largest sample) took 568 ms to engrave and 765 ms from tap to first page (NFR-03 limit 1.5 s). Memory footprint was 109 MB with the score and the 30 MB SoundFont loaded (NFR-04 limit 400 MB). Not a 100-page score: no such sample exists.
  - **Not verified on the device:** backup and restore through the real share sheet and the Files app, 60 fps scrolling (not measured), NFR-01 on an A14 iPad (only the Mac and the A17 Pro were available), and a run with the network off.
  - **Product owner check on the iPad mini (2026-11-22):** "all checks works". That covers backup and restore, the share sheet and the network-off run.

- [x] Remaining P1/P2 features (2026-11-22).
  - **VIEW-05 transposing instruments and concert pitch:**
    - `<transpose>` (chromatic, octave-change, double) is parsed, carried to later bars and written back, and the part plays at concert pitch.
    - "Klingande tonhöjd" in "•••" shows the written notes at concert pitch. It is offered only for scores with transposing parts and remembered per score.
    - Tests: `view_05_*` (score + timeline, 5 new).
    - None of the sample scores has a transposing part, so on real files this is unverified beyond the fixtures.
  - **PLAY-11 M4A:**
    - Practice tracks export as AAC .m4a (256 kbit/s via AudioToolbox, about a fifth of the WAV size) or WAV; the choice is in the Export menu.
    - A 3 s render encodes to an MPEG-4 file of 3.000 s (afinfo; limit ±10 ms).
    - The app crate's tests now run in CI.
  - **LIB-06 correcting scanner mistakes:**
    - "Rätta noter" in the notation of your own scores. Tap a note (nearest note head within 28 px), then move it up or down a step in the key, or make it a rest.
    - `edit_note` changes only that `<note>`. The first version is kept in Documents/.originals.
    - Tests: `lib_06_correct` (4) and a harness scenario.
    - Bug found: the play cursor caught taps on the notes of the current bar.
    - Not yet possible: changing rhythms, adding or removing notes, or changing lyrics.
  - **PERF-04 backing tracks** (core by a worker: symphonia decode, sinc resampling, WSOLA stretch, markers on the exact frame, 17 tests):
    - In "•••": add a recording (M4A/MP3/WAV/FLAC/AIFF) to any score.
    - It plays as its own mixer channel with the score, or alone for PDF-only scores.
    - An offset lines it up, and "Vänd till sida N här" adds a page turn at the current time. Turns move the PDF or notation page during playback.
    - Exports include the recording.
    - Not verified: MP3 (there is no encoder here to make a test file), and how WSOLA sounds on real voices at 70% tempo.
  - **DATA-02 sync:**
    - `cantor-sync` (by a worker): each device appends to its own log in the shared folder, and score files are stored once by their sha256.
    - Merge rules:
      - files: last writer wins per path
      - library.json: last writer wins per key (a concurrent title edit and tag edit on the same score do not merge field by field)
      - annotations: an observed-remove set with global ids
    - 15 `data_02_*` tests, including a property test over 24 seeds and concurrent syncs from two threads.
    - In the app: About → "Synka mellan enheter" → choose a folder with the Files folder picker (kept as a security-scoped bookmark). Sync runs on launch, when returning to the app, and with "Synka nu".
    - An app test syncs two libraries through one folder and gets the same library hash.
    - Not verified: iCloud Drive's delayed download of other devices' files on a real iPad (the "pending" count covers files that have not arrived yet), and two real devices.
  - **Quality checks:**
    - 272 tests pass.
    - Accessibility audit: 0 findings.
    - All UI scenarios pass.
    - Coverage per crate: 87.7% to 94.9%.
    - Only the parked singing P0s are without tests.
  - **Rearranging the library (iOS home-screen style):**
    - Long-press a piece, a list tab or a setlist row to pick it up. Edit mode turns on: the cards wiggle, a drag starts at once without another long press, and "Done" ends it.
    - Drag to an edge of another piece and the others slide aside.
    - Hold over the middle of another piece to make a new list with both of them (like an iOS folder).
    - Drop a piece on a list tab to add it to that list.
    - "Sortera A–Ö" and "Sortera på tonsättare" save the sorted result as the new manual order.
    - The order is saved in `library.json` (`score_order`, `setlist_order`) and syncs like other library keys.
    - Setlist rows can be dragged; the ↑/↓ buttons remain for VoiceOver and keyboard users.
    - How it stays smooth (`reorder.ts`):
      - Positions are measured once when the item is lifted.
      - During the drag only CSS transforms change, and only when an item changes slot.
      - The DOM is reordered once, on drop.
      - An item only moves aside after the finger has stayed on it for 90 ms, so passing over it does not shuffle it. The engine also never toggles between two slots.
    - Harness (WebKit, iPad mini size) measured every frame while dragging:
      - Median 17 ms (60 fps). Worst frame 18–21 ms. No dropped frames, where a dropped frame would show as a gap of 33 ms or more.
      - The DOM does not change during the drag.
      - No transforms are left behind.
      - The order is saved.
    - Test: `set_01_manual_order_…` in the library crate.
    - Not verified: frame timing on the real iPad mini, and drag feel with a finger.
  - **Text recognition on the device (LIB-03 from the page, step 1 of on-iPad recognition):**
    - New crate `crates/ocr` uses Apple Vision text recognition. It runs on the iPad and the Mac with no network. Swedish (`sv-SE`) is on the list since macOS/iOS 26; checked on this Mac (macOS 27): "Vårvindar friska", "för blandad kör" and "Alfvén" come out with å, ö and é.
    - A title-page reader turns the recognised lines into title, subtitle, composer, arranger, lyricist and choir type (SATB/TTBB/SSAA). It knows Swedish and English credit words ("Musik:", "Arr. af", "Text:", "Words and Music by", "Arranged by" with the name on the next line), names carried onto a second line, ALL CAPS names, years in brackets, and the usual layout (lyricist left, composer right).
    - In the app: Info → "Läs från sidan" renders page 1 with pdf.js, recognises it on the device and fills only empty fields (and the title while it is still the file name). Lyricist and choir type go into the tags. It says what was filled, so the user checks before saving.
    - Tests: 7 `lib_03_*` tests in `cantor-ocr`, including a public fixture page (`fixtures/ocr/title_page_sv.png`) through the real recogniser. Coverage 96.5%. Harness step `lib_03 read title and credits from the PDF page`.
    - Tried on the 12 private sample PDFs on the Mac:
      - Title right on 11 of 12. Glimmande Nymf gives "Fredmans Epistel Nº 72.", which is what is printed largest.
      - Composer right on 9 of 12. Bacchi, Glimmande Nymf and Supa klockan print none.
      - Arranger and lyricist right wherever they are printed. One wrong lyricist: Glimmande Nymf's "Mauskörs Bröder" (it is a dedication).
      - Choir type found on the 4 pages that state it.
      - 0.2–0.5 s per page once warm. The first call after a restart took 66 s on the Mac while macOS compiled the model.
    - Not verified: speed and the Swedish language list on the iPad mini itself, and the first-call delay there.
    - Checked end to end on the Mac:
      - pdf.js in WebKit rendered the Glimmande Nymf scan to a PNG, the same way the app does. The real recogniser read that exact PNG in 357 ms and found the title and the arranger.
      - Edge cases: a blank page returns nothing (no error). A 300 px wide thumbnail still gives the title. A lyrics-only page gives a wrong "title" taken from the verse; the user sees what was filled before saving.
    - Packaging: the first iPad build did not link Vision.framework. objc2 only names the framework inside the static `libapp.a`, which Xcode's link step does not see. Fixed in `project.yml`; `otool -L` now shows Vision in the app binary.
    - Note recognition on the iPad (step 2), measured 2026-11-23 (`docs/omr-engine-comparison.md`):
      - **oemer is ruled out.** It needs 5–7 GB of memory, takes about 5 minutes per page and agrees 13% with Audiveris.
      - **homr is the only candidate.**
        - On 6 of 12 scores its notes match Audiveris at 85–100% once the octave is allowed for.
        - It is right where Audiveris is wrong on Jag och min far and I bröllopsgården.
        - It takes about 15 s per page on a Mac M2.
        - Peak memory is 1.4–2.0 GB RSS and up to 3.1 GB footprint, right at the iPad mini's limit.
        - Its models are 129 MB (ONNX).
        - Weak points: it reads every system as "Piano", ignores the tenor 8vb clef, reads no lyrics, and crashed on 8 of 60 pages.
        - Its licence is AGPL-3.0, which blocks shipping it in the App Store app without a licence decision.
      - **Spike done the same day:** homr's three models run natively on the iPad mini inside Cantor (ONNX Runtime 1.31.1 from Microsoft's NuGet package).
        - One real page (4 staves) takes 16 s on the CPU and 12 s with CoreML once compiled. The first CoreML run is 30 s.
        - Peak memory is 0.6 GB on the CPU and 1.2 GB with CoreML, well under the limit. The 3 GB seen before was Python.
        - Results are identical to homr in Python: every segmentation pixel, and 117 of 117 decoder tokens.
        - The app grows by 9 MB; the models add 129 MB.
        - Not done: porting homr's non-ML half (about 6,000 lines of Python/OpenCV, estimated 2–4 weeks).
        - Licence: homr's code and weights are AGPL, and no commercial licence is available. Its training data is permissive (CC0, CC BY, MIT).
        - The options are in `docs/omr-engine-comparison.md`: accept AGPL, get a legal view on using only the weights, train our own models, or keep recognition off the device.
        - Waiting on the product owner's licence decision.
        - Decided 2026-11-23: the product owner accepts AGPL for homr. `crates/homr` (port of homr 0.7.1) is AGPL-only, without the app store permission.
      - **LIB-10 on-device conversion (2026-11-23, in progress):**
        - Done, app side: `app/src-tauri/src/convert.rs` is a one-thread background queue. It writes `<stem>.musicxml` atomically beside the PDF and emits `convert` events (Progress/Done/Failed). `apple_convert.rs` renders PDF pages to 300 DPI grey PNGs with CoreGraphics and posts a local notification on iOS. Tests: `lib_10_*` (5) pass on the Mac.
        - Done, UI: "Read the notes" on a PDF-only score, progress "page n of m", a notice with Open when done, and failures in plain words. Harness step `lib_10 …` passes against mocked events.
        - Fixed 2026-11-30 (found in 1.1.1): the UI matched event kinds `Progress`/`Done`/`Failed`, but Rust sends `progress`/`done`/`failed`. Every progress event looked like "done": the ready notice came early and the open piece was reopened about 50 times a page, so it could end without notes and never play. The harness used the same wrong names. Now pinned by `lib_10_event_wire_shape_matches_the_ui`, and the harness step sends the real shape. A late `open()` can no longer overwrite a newer one. Not yet verified on a device.
        - Done 2026-11-30, bad scans: PDF pages with `/Rotate` now render upright (`lib_10_rotated_pages_render_upright`; EP 69 was read sideways, 1 system instead of 5). Each page is cleaned before homr (`scan_clean.rs`: Otsu threshold, specks under 12 px removed, ink thickened by 1 px; `CHOIRBIRD_HOMR_RAW=1` skips it), **but only scanned pages** (`cantor_library::scan::scanned_pages`: a raster image of at least 1000 px a side and 2 MP; `lib_10_scanned_pages_are_told_from_engraved_ones`). Cleaning engraved pages made them worse: on "Have Yourself a Merry Little Christmas" (private, Lorelei Julborg 2026) the thin grey line joining choir and piano staves was lost, 3 systems of 2 staves became 6 single staves. Christmas Day (engraved) read the same with or without cleaning. EP 69 (private photocopy) against a MIDI of the piece: melody notes right went from 85% to 99%; key and time now right. Lacrymosa p1 and p2 stayed the same or got better. Deskewing alone made EP 69 worse, so it is not used. Android's `PdfRenderer` path does not handle `/Rotate` yet (not checked).
        - Done 2026-11-30, staff layout (LIB-13): `cantor_score::staves` / `apply_staff_layout` split the read score into one part per group of staves (named, GM program, guitar and treble-clef tenor an octave down). Defaults in `app/ui/src/lib/staves.ts`; clefs that settle it are used without asking, others open "What are these staves?" (`StaffDialog.svelte`); "Staves" on the score changes it later, always from the score as read (kept in `.originals`). Tests: `lib_13_*` (score 4, app 1, harness 1; real EP 69: 2 parts, 215 notes kept, `lib_13_real_ep69_song_and_guitar`). Not verified on a device or with VoiceOver.
        - Done 2026-12-01, arrangement per system (LIB-14): `cantor_score::systems` / `resolve_arrangement` / `apply_arrangement` (staves.rs) give each system (from `<print new-system|new-page>`) its own role per staff over the LIB-13 layout; a choice carries forward until the next choice or a system whose clefs differ, "only this system" overrides one; parts are role names in order of first appearance and rest (whole-bar rests, same bar lengths, so one Timemap) where they do not play. Saved in `.originals/<stem>.arrangement.json` (versioned, serde defaults), kept when the score is read again; `set_arrangement` command; set bundles carry it as `scores/<name>.arrangement.json` and the receiver shows it read-only. UI: "This system is…" (`SystemDialog.svelte`) from the ••• menu for the bar under the cursor, systems list with change markers and Reset all in Staves. Tests: `lib_14_*` (score 5, library 1, app 2, harness 1). Not verified: on a device, with VoiceOver, with a real multi-system homr reading (EP 69 was not read on this machine), the notation view of a part whose staff count changes between systems, ConductorBird's own editing flow beyond the shared reader.
        - Done 2026-12-01, bar cursor on PDFs read by homr (LIB-15, plan `docs/plans/lib-15-pdf-bar-cursor.md`): homr returns each system's place on the page and its barlines (`barlines.rs`: column ink per 5-line staff, so the blank gap between staves and grand staves work; searched on the original page, not the 1920 px CLAHE image; strokes within 4 line spaces of a line's start are not barlines); the converter writes `<stem>.measures.json` with `fit` exact (barline count = measures of the system) or estimated (even split); a hand-made or Audiveris map is never overwritten. Reader: an estimated bar shows as a band over its line plus a dashed bar; setting "Bar marker on PDFs read by ChoirBird" (show the bar / line only), sv/en. Tests: `lib_15_*` (homr 7, app 3) and the ignored `lib_15_real_pdf_bar_map`. Measured on EP 69 (scanned, worst PDF here): 25 bars, **19 exact, 6 estimated**; lines 1-4 match the printed barlines by eye (overlay); line 5 stays estimated because homr read 6 bars where 5 barlines are printed. Not verified: on a device, phone photos, other scans, a harness step for the band, VoiceOver.
        - Fixed 2026-11-30 (LIB-10/13): read voices are timed one note after another and fitted to their bar (`fit_read_score`, `lib_10_read_voices_are_timed_in_order_and_fit_their_bar`); EP69b from the iPhone went from 5/25 to 24/24 bars in 2/4. Next (planned, mainly ConductorBird): an arrangement saved per score and per system, saying which instrument plays each staff on each line (see ROADMAP phase 1). Today one layout holds for the whole score.
        - Fixed 2026-11-30 (PLAY-01): a slur over several repeated notes held them as one note. Now only an arc between two neighbouring notes of the same pitch joins them (`play_01_long_slur_over_repeated_pitches_strikes_each_note`). This matters because homr reads some hairpins above a bar as slurs. homr itself still mistakes hairpins for slurs (not fixed).
        - Partly fixed 2026-12-01 (LIB-10, hairpins read as slurs): homr's transformer has no hairpin token, so a wedge inside the staff strip can come out as a slur. Not a port bug: our preprocessing (CLAHE) matches homr 0.7.1 stage by stage, and homr does not filter slurs either. **More contrast does not help**: on the Kunglilje scan (4 pages, many long hairpins) homr read 45 slurs on the raw page and 47 after `scan_clean.rs` (Otsu black/white + thicker ink). New stage `crates/homr/src/hairpins.rs` (ours, not homr's) runs after staff detection: connected ink outside the staff bands that is long (≥ 3 staff spaces), low (≤ 2), thin, and whose top and bottom edges are both straight (quadratic bend < 0.15 space, slope < 0.35) is painted with the paper colour; slurs bend, so they stay. Measured (slur starts before → after; wedges erased): Olaf Trygvason (engraved, no slurs, only ties) 6 → 4 (61 erased); Lacrymosa 5 pages 0 → 0 (20 erased, same output; the golden test against Python still passes); The Anchor Song 7 → 7 (real slurs kept); Kunglilje scan 47 → 47 (6 erased: its hairpins touch stems, flags and dynamics); synthetic fixture and 3 blurred, low-contrast copies 3 → 3 real slurs kept (7/7/2/2 wedges erased); calypso, EP 69 unchanged. Tests: `lib_10_hairpins_are_not_read_as_slurs`, `lib_10_ink_touching_the_staff_and_short_marks_stay`, `lib_10_wedge_kinds_and_unit_size`, `lib_10_hairpin_fixture_keeps_slurs_and_erases_wedges` (fixture `fixtures/omr/hairpins/`, our own drawing). Not verified: on a device, on phone photos, and the remaining false slurs (wedges touching other ink, as in Kunglilje). Wedges are found but not yet written as MusicXML `<wedge>` (no note positions from the transformer to anchor them).
        - Behind the `homr` cargo feature, which is off by default. Without it the button is hidden and `convert_status` reports no recognition.
        - Done, recognition: all 7 homr stages are ported to Rust in `crates/homr` and match homr 0.7.1 stage by stage on Lacrymosa p1. `lib_10_homr_page_to_musicxml_matches_python` takes the page image to the same MusicXML as homr (apart from homr's `imgpos` comments) in 9.3 s on the Mac CPU.
        - Done, on the Mac with the real pieces: `lib_10_real_lacrymosa_pdf_converts_on_the_mac` (ignored, needs the models). CoreGraphics renders the 5-page public PDF, homr reads it through the queue, and the result is 30 measures and 5 parts (4 voices and piano) in 97 s.
        - Done, packaging: `HOMR=1 tools/ipad.sh device` bundles the models (123 MB), links ONNX Runtime 1.31.1 for iOS (SHA-512 pinned) and writes `gen/apple/homr.xcconfig`. The IPA is 166 MB against 45 MB without recognition. Default builds strip both.
        - Done, on devices (2026-11-24, `CHOIRBIRD_CONVERT_SELFTEST` hook, first run after install, CoreML for segmentation and encoder):
          - iPad mini (A17 Pro): 5 pages, 30 measures in 110 s. The first 55 s is loading the models and CoreML compiling them; after that about 10 s a page. Peak memory 1.6 GB.
          - iPhone 16: 30 measures in 59 s. About 19 s to load, then about 8 s a page. Peak memory 1.6 GB.
          - The iPad and the iPhone wrote the same MusicXML byte for byte. It differs a little from the Mac run: 1580 notes in both, 98.7% of notes equal, 9 small differences (a slur, a rest, a voice). The likely cause is CoreML's numbers, since homr's CoreML segmentation is known to differ from the CPU on 98 pixels of this page. Not proven.
        - Done, a private forScore score (`Christmas Day - F dur.4sc`, 6 pages, not in git):
          - Mac, release, CPU: 53 measures (voice and piano) in 65 s, name unchanged (`lib_10_private_4sc_converts_and_keeps_its_name`, ignored, needs `CHOIRBIRD_4SC`).
          - This found a LIB-07 bug: a `.4sc` dropped into Documents was imported as "… (2)". Fixed, test `lib_07_4sc_dropped_into_the_library_keeps_its_own_name`.
          - iPad mini simulator (debug build, CPU): imported under its own name, 53 measures in 262 s (about 20 s a page; debug, and the simulator is slower), peak 0.7 GB. The library shows "Christmas Day - F dur" with "plays", and the in-app notice offers Open. 99.9% of notes are equal to the Mac run (1 difference in 1419 notes).
          - The simulator's CoreML found no staves on any page, so the simulator now runs on the CPU (`homr_recognizer.rs`). Real devices keep CoreML.
          - The notification permission is asked only when the first conversion finishes. Better to ask when "Read the notes" is tapped (not done).
          - iPad mini, release build, CoreML (2026-11-24): the `.4sc` imported under its own name, 6 pages became 53 measures in 46 s (20 s model load with a warm CoreML cache, then about 4.5 s a page), peak 1.6 GB, name unchanged after conversion. 99.9% of notes equal to the Mac CPU run (1 difference in 1419 notes).
          - iPhone 16, same build: 53 measures in 47 s (20 s load, about 4.5 s a page), peak 1.6 GB, name unchanged; its MusicXML is byte for byte the iPad's.
          - Fixed 2026-11-24 (*Abide with me*, private, 4 pages): a page that goes from one solo staff to S, T, B joined by a bracket, then T and B on a grand staff, came out as one part, and pages with more parts were joined into the wrong lines. homr 0.7.1 has the same fault; the port now differs from homr on purpose (see `crates/homr/README.md`). After the fix, on the Mac and the iPhone 16 (44 s): 4 parts over 75 measures, soprano alone in bars 1 to 15, tenor and bass from bar 16, baritone solo from bar 57. Lacrymosa still equals homr byte for byte.
        - Not verified: whether the CoreML differences make the result worse than the CPU result, the notification text, the reload of an open piece, photos or scans, and memory on older devices with less RAM (1.6 GB peak).

  - **Licence and monetisation (decision 2026-11-23):**
    - The Cantor client app becomes AGPL-3.0.
    - If it earns money, a separate company sells Cantor Choir, Cantor Band and Cantor Conductor.
    - Feasibility and plan: `docs/monetization-feasibility.md`.
      - Sell services (org server, recognition, singing renders) and content (prepared voices), not locked features in the AGPL app.
      - Grant an AGPL section 7 App Store permission for our own code now, while there is one copyright holder, and require a CLA from contributors.
      - Keep homr out of App Store builds until a lawyer has answered on its weights, or we train our own.
      - Conductor org seats under App Review guideline 3.1.3(c) need App Review's confirmation.
    - Not yet done: the `LICENSE` file, the CLA, the lawyer review, the company.

  - **Open-source readiness (2026-11-23):**
    - Licensing:
      - `LICENSE` (AGPL-3.0, verbatim from gnu.org).
      - `LICENSE-EXCEPTIONS.md` (section 7 app store permission).
      - `CONTRIBUTING.md` (CLA v1, transferable to a future enskild firma).
      - Licence fields in `Cargo.toml` and `package.json` set to `AGPL-3.0-only`.
    - Checks in CI:
      - `tools/licenses.py`: dependency allow-list. Self-test passes; tested to fail on an LGPL crate; 344 packages pass.
      - `THIRD_PARTY_NOTICES.md`: generated, and CI fails when it is stale.
      - `tools/check_docs.py`: every path and link in the main docs exists. Tested to fail on a planted broken link.
    - About shows the licence and the source link (UI scenario `about licence`).
    - Docs:
      - `docs/ARCHITECTURE.md`, written from the code; names checked against the crates.
      - `AGENTS.md` (and `CLAUDE.md` pointing to it).
      - `docs/DEVELOPING.md`, `docs/README.md` (index), the README rewritten.
      - `SECURITY.md`, `CODE_OF_CONDUCT.md`, PR and issue templates.
    - Git history checked:
      - No private scores; only public fixtures and the soundfont.
      - No keys.
      - Private score names appear only in test names and docs.
      - The Apple team id is in the Xcode config.
    - Phases, including what waits for the firm: `docs/ROADMAP.md`.
    - Before publishing:
      - Add a UI-harness fixture that needs no private scores.
      - Remove the maintainer path from the CI runner config.
      - Have a lawyer review the section 7 permission and the CLA.

  - **Score header on import, and a choosable start view (2026-11-23):**
    - **Bug fixed:** MusicXML imports showed the file name ("the-anchor-song") instead of the file's own title.
      - Fix: `cantor_score::Header` now reads, in order:
        - `<work-title>` / `<work-number>`
        - `<movement-title>` / `<movement-number>`
        - `<creator>` composer, arranger and lyricist/poet, plus `<rights>`
        - typed `<credit>` text
        - for untyped credits, the biggest font on page 1
      - Placeholder titles such as "Untitled score" are ignored.
      - The writer keeps the header, so OMR results and note corrections no longer lose it.
      - `read_header` reads only the part before `<part-list>`, so listing the library stays cheap.
      - The library shows the file's title. Metadata (title, composer, arranger, lyricist as a "Text: …" tag) is filled once per score from the header and never overwrites user edits (`seeded` set in `library.json`).
      - A PDF imported after its MusicXML, or the other way round, now pairs with it instead of becoming "name (2)".
      - Tests:
        - `lib_01_header_*` (6): MuseScore, Finale-style movement title, Dorico-style typed credits, untyped credits, placeholders, round trip, note correction.
        - `lib_01_title_composer_arranger_from_the_file_not_the_file_name`.
        - `lib_03_metadata_seeded_from_the_file_header_never_over_user_edits`.
      - The old test `lib_01_musicxml_imported_and_listed_as_playable` had encoded the bug (it expected the file name); it is corrected.
    - **Start view (LIB-04):** "Visa:" picks setlists (default, "All scores" selected), genre, tags, composer, arranger, rating or difficulty.
      - Each value gets a tab with a count; scores without a value appear under "None".
      - The choice and the selected tab are saved in `library.json` (`home`) and restored on start.
      - Tests: `lib_04_home_view_defaults_to_all_scores_and_persists`, plus UI scenario `lib_04 start view` (group by tags, filter, restart, restored).
    - **Public test scores in `fixtures/scores/`:**
      - *The Anchor Song*, TB arrangement by the product owner. Arrangement © HKH; the song's copyright belongs to Björk / her publisher. **2026-11-25: taken off GitHub** (product owner): untracked and git-ignored (`/fixtures/scores/the-anchor-song/`), kept only on local machines, and removed from the whole git history. Its tests skip with "private sample not present" when the folder is absent, like the other private samples; the app's page-count check uses a two-page PDF written in the test instead. Only Lacrymosa is public.
        - History rewrite 2026-11-25 (`git filter-repo --invert-paths --path fixtures/scores/the-anchor-song` on a mirror; full backup `~/dev/cantor-backup-before-anchor-scrub-2026-11-25.bundle`): `main`, both `phase5/*` branches and tags `v0.2.0`, `v0.3.0`, `v0.3.1`, `v0.3.2` force-pushed with both rulesets switched off for the push and on again right after. A fresh clone of GitHub has 0 paths under `the-anchor-song` in any ref; the tree of `main` is unchanged apart from the folder. Commit hashes changed for every commit after 2026-11-23 (tags too; the tag names and the source they point at are the same apart from the folder).
        - **Left:** GitHub still serves the old, now unreferenced commits and blobs by their full SHA (checked: the commit that added the PDF still answers) until its garbage collection drops them. To remove them at once, ask GitHub Support to purge cached views and run GC on `hkhard/Cantor` (repository has 0 forks and no pull requests, so nothing else holds them). Other clones made before 2026-11-25 (none known besides this Mac) still have the files.
      - Mozart *Lacrymosa*, SATB + piano: MusicXML, PDF, MuseScore and MP3; public domain. Its title and composer exist only as untyped credits, which tests the fallback.
    - Not verified on the iPad yet: the start view and the titles of the user's own imported files.

  - **PDF cursor without OMR, and combining MusicXML with its PDF (LIB-05, 2026-11-23):**
    - **Problem:** Lacrymosa and The Anchor Song had a MusicXML and a PDF but no cursor on the PDF, because measure maps only came from OMR (Audiveris).
    - **Measure boxes from the file's own layout** (`cantor_score::layout_measure_boxes`).
      - MuseScore, Finale, Dorico and Sibelius exports carry:
        - page size and odd/even margins
        - `<print new-system|new-page>` breaks
        - system margins and distances
        - measure widths
        - staff distances per part and staff
      - From these, the box of every measure on the engraved page is computed.
      - Used only when the PDF's page count matches the layout's. The result is cached as `<stem>.measures.json`; an existing map (from OMR) wins.
      - Checked by drawing the boxes over the real PDFs (`tools/measure_overlay.py`):
        - Lacrymosa: 30 measures, 5 pages, every box on its bar.
        - The Anchor Song: 53 measures, 2 pages, on its bars, including the repeat and coda measures.
      - Tests: `lib_05_measure_boxes_*` (3), plus app test `lib_05_pdf_cursor_from_musicxml_layout_cached_and_guarded`.
    - **Combine suggestion.** When a MusicXML-only and a PDF-only score have the same title, or the PDF's `/Title` or page-1 text contains the score's title, the library asks: "… look like the same piece. Combine them so the cursor follows along in the PDF?"
      - Choosing Combine:
        - moves the PDF and its annotations to the score;
        - merges metadata;
        - repoints setlists.
      - "No, they differ" is remembered.
      - Tests: `lib_05_suggests_pairs_by_title_or_first_page_text`, `lib_05_combine_moves_the_pdf_and_its_files_to_the_score`, plus UI scenario `lib_05 suggest combining …`.
    - **MuseScore `.mscz`:** accepted on import and through Open in, and kept beside its MusicXML/PDF (backed up, synced, deleted with the score).
      - Cantor cannot play `.mscz` itself. Imported alone, it says to export MusicXML and PDF from MuseScore.
      - Test: `lib_05_mscz_is_kept_with_its_score_not_played`.
    - **Not covered:**
      - Files without layout information (hand-written MusicXML, our own OMR output) still need OMR maps.
      - A PDF engraved with different settings than the MusicXML (page count differs) gets no cursor, on purpose.
      - Box height covers the whole system, not single staves.
      - Not yet checked on the iPad.

  - **Instruments per voice, and voice sets for choir types (PLAY-09, 2026-11-23):**
    - **In the mixer:** "Instruments" opens a picker per voice: all 128 General MIDI instruments, grouped by family. The change sounds at once, also while playing, and is remembered per score.
    - **Voice sets** give instruments for a whole choir at once, with separate instruments for divisi lines.
      - **Built in:**
        - Classic (distinct colours, the old default)
        - Choir aahs, Voice oohs, Piano, Organ
        - Strings for SATB, TTBB and SSAA
        - Woodwinds for SATB and SSAA
        - Brass for SATB and TTBB
      - **Own sets:** "Save as set" saves the current mixer as your own set; own sets can be removed.
      - **Defaults:** each choir type (mixed, male, female) has a default set ("Make default for male choir"). Choosing a set for a score reopens it with that set.
    - **Order:** a voice's own choice, then the score's set, then the default set for its choir type (from the user's choice, the title, or which voices the score has). Piano and other instrument parts are untouched by choir sets.
    - **Tests:**
      - `play_09_change_instrument_of_a_voice` (engine)
      - `play_09_instruments_per_score_and_voice_sets` (store)
      - `play_09_instrument_order_own_choice_then_voice_set_then_default` (app, on Lacrymosa)
      - UI scenario `play_09 …`
    - **Not verified:** how the sets sound on the iPad (GeneralUser GS samples). The built-in sets are a first proposal to adjust by ear.
  - **Demo scores (2026-11-23):** app builds bundle only what `tools/demo-scores.txt` lists. Today that is Lacrymosa only (public domain), with its PDF and a measure map from its layout. `tools/bundle_demo_scores.sh` empties the folder first, and `tools/ipad.sh` uses it.

- **Priority change (2026-11-23):** the product owner put the finished iPad app first (ROADMAP phase P) and moved sharing with instructions and Band groundwork to ROADMAP phase 5. The two agents on those did not stop at once and committed core code before they ended: BAND-01/02 (chord symbols parsed, transposed, kept on write), BAND-03 (instrument key C/Bb/Eb/F in the score crate and settings) and SET-03/04/05 (instructions, part hints, item notes and practice tracks in the store, sync and `.cantorset` v2). These pass their tests and stay; their UI is kept in the app but is phase 5 work: not reviewed by the product owner, not tried on the iPad. A snapshot of the unreviewed state is on branch `phase5/set-03-ui`.
  - **Combine later (LIB-05, product owner report):** after "No, they differ" there was no way to combine a MusicXML and a PDF. Info on a notes-only or PDF-only score now offers "Combine with" and lists the other halves in your library (suggested ones first). Tests: `lib_05_combine_by_hand_after_answering_no` (app), harness `lib_05 combine later from Info after answering no`. Not verified on the iPad.
  - **CI note:** `lib_03_vision_reads_swedish_title_page` failed on the self-hosted Mac with `CRImageReaderError 1` while its disk was 98% full; it passed after freeing 6 GB of build caches. Vision needs disk for its model cache.
- **`cantor-omr` director command (LIB-06, ROADMAP phase 1, 2026-11-23):** `cantor-omr convert <pdf|4sc|4ss>... [--out DIR] [--set NAME]` writes per piece `<title>.mxl`, the original `<title>.pdf`, `<title>.measures.json` and `<title>.mid` (title from the score header for PDFs, the forScore title for .4sc/.4ss); `--set` writes a `.cantorset` (`cantor_library::bundle`). `cantor-omr doctor` checks Audiveris, Tesseract languages and the scan cleaner. Messages in Swedish or English by `LANG`, errors in plain language with what to do (download link when Audiveris is missing). The measure-map picker moved from `examples/export_pdf_maps.rs` into `measure_map::map_for_work`. Guide: `docs/guides/pdf-to-cantor.md`.
  - **Tests:** `lib_06_convert_writes_titled_files_and_an_importable_set`, `lib_06_convert_keeps_forscore_titles`, `lib_06_convert_explains_failures_and_missing_audiveris`, `lib_06_doctor_lists_what_is_missing` (real binary, stand-in Audiveris script), `lib_06_cli_parses_convert_options`, `lib_06_cli_explains_errors_in_both_languages`. omr coverage 88.0%.
  - **Measured:** the real Audiveris on `fixtures/scores/mozart-lacrymosa/*.pdf` took 3 min 24 s on the 8 GB Mac. It gave 5 parts, 30 measures (the same as the MusicXML) and 733 notes, a 30-box measure map, and the title "From "Requiem in D Minor", K. 626" from the header. The `.cantorset` imports (`lib_06_real_cantorset_imports`, opt-in with `CANTOR_E2E_SET`).
  - **Not verified:** a non-developer following the guide; installing with `cargo install` on a clean Mac; opening the set by AirDrop on an iPad; scanned (not engraved) PDFs through the new command; Windows.
- **Phase P: Swedish and English complete, first run (NFR-10, 2026-11-23):** `tools/i18n_check.mjs` (`nfr_10_sv_en_localisation_complete`, CI UI job) checks that every key has sv and en, every `t()` key exists, and no Svelte markup, label attribute or dialog call has literal text. The last literals moved into `i18n.svelte.ts`: language names, key placeholder, GM instrument families, stamp names, About licence lines, default part and mix names, set prev/next labels. First run: with no scores of the user's own the library shows how to add scores (Importera, AirDrop/"Open in", Files › On My iPad › Cantor) and a "Try Lacrymosa" card; the first opened score shows a one-time hint (tap a bar, mixer, turn pages), remembered in the library store (`hints_seen`, command `mark_hint_seen`), no animation with reduced motion.
  - **Tests:** `lib_01_first_run_hint_is_remembered_in_the_store`; harness steps `lib_01 first run: empty library …`, `lib_01 first open shows a one-time hint …`, `lib_01 hint has no animation with reduced motion` pass; a11y adds the `first-run` and `reader-hint` screens, 0 findings.
  - **Not verified:** a fresh install on the iPad; VoiceOver reading the hint; the wording checked by the product owner; text inside Rust error messages and the share sheet is not covered by the check; the checker is pattern-based (strings built in script code and shown with `{x}` are not seen).

- **Phase P: robustness (NFR-13, 2026-11-23):** every Tauri command runs inside a panic guard (`app/src-tauri/src/guard.rs`, `guarded()` around the invoke handler): a panic rejects the call with "Internt fel / internal error: …" instead of aborting the app, and poisoned mutexes recover. Archive reads are capped at 512 MB (MXL, forScore gzip, backup, `.cantorset`); an `.mxl` must really unpack before it is imported. Imports, annotations, track info and the measures cache are written atomically (temp + rename); `library.json` already was. Failed imports show a plain sv/en message (`lib.importFailed`).
  - **Tests:** `nfr_13_*` in `crates/library/tests/nfr_13_corrupt_input.rs` (empty, random, truncated, bit-flipped, wrong extension, huge declared zip size; MusicXML, MXL, PDF, .4sc, .4ss, .mscz, .cantorset, backup; a failed import leaves the library unchanged; a crash mid-write leaves `library.json` intact) and `nfr_13_panicking_command_returns_plain_error`, `nfr_13_poisoned_lock_recovers`, `nfr_13_invoke_guard_reports_and_survives` in the app. All pass.
  - **Found:** a truncated or damaged `.mxl` was accepted by import (only the `PK` header was checked) and then failed at open; now refused at import. Archive entries were read without a size limit.
  - **Not verified:** a real panic inside a running app on the iPad (the guard is tested on the wrapper, not through WKWebView); the cpal audio callback is not wrapped (a panic there would stop sound, not tested); release builds must keep `panic = "unwind"` for the guard to work; low-memory and background/kill/reopen on the device; other UI error paths that still swallow errors (`.catch(() => {})` for non-critical calls).
- **Skins readable (VIEW-06, product owner report 2026-11-23: "the skins are a bit difficult to read"):** the page itself is now one of three: black on white (light), black on sepia `#F5ECD7` (sepia), light grey `#E6E6E6` on black (dark). Before, dark was cream on navy and sepia was brown on cream, and a stray `.note` rule painted every engraved note head in the muted UI grey (`#9AA3B8` in dark, 7.3:1 instead of the paper ink). The original PDF follows the skin too: after pdf.js renders the page, each pixel's lightness is mapped from ink to paper, so engraved and scanned PDFs both turn black-on-sepia or grey-on-black (before, the PDF stayed white in every skin). The grey frame, page number and cursor/loop colours use skin tokens. Accent darkened to pass 4.5:1 as text on light (`#8F5208`, 5.5:1) and sepia (`#8A4F07`, 5.3:1); playing notes on paper `#9A3412` (7.3:1 on white).
  - **Measured** (`tools/ui_harness/skins.js`, part of `run.sh all` in CI; fails under 7:1): light 21.0:1 (PDF and notation), sepia 17.9:1, dark 16.8:1. a11y: 0 findings in all skins and languages; harness 43 scenarios pass.
  - **Not verified:** on the iPad screen and in a dim room; how fast the PDF recolouring is on the iPad mini (one pass over the page's pixels per render); scanned PDFs with grey backgrounds (they map to a lighter ink, not to pure paper).
- **Reading on the iPad (product owner requests 2026-11-23):**
  - **No singing in the UI (vox_00):** the library note about sung lyrics is gone. `tools/i18n_check.mjs` now fails on any UI string that mentions sung lyrics or singing voices, and the harness step `vox_00 …` checks the library screen. Singing stays parked (section 8).
  - **Landscape fits the width (VIEW-07):** in landscape, single and half-page modes zoom the PDF page to the reader's width and scroll vertically; if the tallest system would not fit, the page is zoomed out just enough. Opening a page starts at its first system, the side zones and pedals scroll down the page before turning, and following the music scrolls the playing system into view. Harness `view_07 …` at 1133×744: page as wide as the pane, bar 1's system fully visible, the last system on page 1 scrolled into view.
  - **Tap moves one bar (PERF-06):** an option under "•••": the right and left side zones move the cursor one bar forward or back (PDF and notation), so a score can be tapped through; the page follows. Harness `perf_06 …`: 3 right taps from bar 1 land on bar 4, one left tap on bar 3.
  - **Swipe turns pages like a book (PERF-05, reworked after product owner feedback "feels awkward"):** the page's leading edge now follows the finger and folds back: the lifted part of the page is covered, the back of the sheet lies folded over it with a shade along the fold, and letting go past a quarter of the width (or flicking) completes the turn, otherwise the page falls back. Vertical drags stay scrolls (`touch-action: pan-y`). Harness `perf_05 drag turns a page like a book …` checks the flap starts at the finger and meets the cover at the fold, a long drag turns, a short drag does not, right drag goes back, vertical drag does nothing. The first version below is replaced.
  - **Swipe turns pages, with a page fold (PERF-05, first version):** on by default, switchable under "•••". A quick horizontal swipe (≥ 60 px, mostly sideways, < 0.7 s) turns a whole page in either view with a 0.3 s fold (a 3D `rotateY` on the page: transforms only); no animation with reduced motion; the release does not count as a tap on a bar. Harness `perf_05 …`: swipe left turns, swipe right goes back, a vertical drag does nothing, the fold is seen.
  - **Bug found:** with a wide window the mixer rendered before its strips existed and threw (`strips[i]` undefined); the reader did not open in landscape. Guarded.
  - **Checked:** harness 47 scenarios pass, a11y 0 findings, skins ≥ 7:1, sv/en check ok.
  - **Not verified on the iPad:** swipe feel with a finger, and that a swipe never starts a scroll or annotation by mistake; the fold's frame rate on the iPad mini; landscape with the mixer open (the page then fits the narrower pane); Apple Pencil touches.
- **Renamed to ChoirBird (2026-11-23, product owner decision):** the app is ChoirBird, focused on choir practice; BandBird and ConductorBird come later. Bundle id `se.nikielhard.choirbird` (so the iPad installs it as a new app beside the old Cantor build; data does not carry over: back up in the old app and restore in the new one). Every user-visible string, the window title, About, share names, backup file names and document type names say ChoirBird; `.cantorset` and `.cantorbackup` keep their extensions (types `se.nikielhard.choirbird.setlist/backup`), so existing files still open. Internal names stay `cantor` (crates, repository, Xcode project `cantor-app`). Icon: the "Songbird" concept from `design/ChoirBird-LiquidGlass-IconSet.zip` as an Icon Composer `ChoirBird.icon` (groups Waves, Beak, Bird; navy gradient, darker in dark mode) with the PNG `ChoirBird.appiconset` as fallback; in-app mark and favicon from the same artwork. Default colours follow the icon: warm cream background, navy text, the bird's coral as accent (`#B83E26` light, 5.0:1 as text; `#A8381F` sepia; `#FF7A5C` dark, 7.2:1). Music pages stay black on white, black on sepia, light grey on black.
  - **Not verified:** the icon as rendered by iOS 26 Liquid Glass on the device (the `.icon` was written by hand from the layers, not saved by Icon Composer); Dark and Tinted home screen variants.
- **Cold-start splash (2026-11-23):** the flapping Songbird (`songbird-flap.gif` from the icon set, 0.8 s loop) on the icon's deep navy. iOS shows the static launch screen (`LaunchScreen.storyboard`: the same Songbird tile on `#0D1B3E`), then the web view shows the animated GIF until the library has loaded and at least one wing beat has played, and fades out in 0.3 s. Only on a cold start (not on a web view reload); with reduced motion a still picture and no fade. Harness `lib_00 cold start shows the flapping Songbird, then the library`. Not verified on the iPad: the seam between the iOS launch screen and the web splash, and the time to first frame.
- **Practice and Performance modes (PERF-07, P0, 2026-11-23):** a "Practice | Performance" switch in the transport bar (also for PDF-only scores). Practice keeps all rehearsal controls (transport, tempo, loop, click, count-in, export, mixer, annotations, instructions). Performance shows only the music, the big turn zones (PERF-01; bar by bar if that option is on) and a small bar at the bottom: back to Practice, previous/next page, a page picker ("3 / 5") to jump to any page, and, when opened from a setlist, previous/next piece and a piece picker ("2/7 Title") to jump to any piece in order; opening the next piece stays in Performance. The "Perform" item in ••• is gone. Harness `perf_07 …`: no transport/top bar/mixer in Performance, bar ≤ 72 px high, next/previous page, jump to page 4, next piece, jump back to piece 1, back to Practice; `perf_01` still passes through the new switch.
- **Intro hint "do not show again" (2026-11-23):** the reader's intro box now has a "Do not show again" checkbox. Without it ticked the hint comes back the next time the app is started and a score opened (once per app run, not on every piece of a set); ticked, it is saved in the library store and never shown again. Harness `lib_01 intro hint comes back until "do not show again" is ticked, then stays away`.
  - **Checked:** harness 49 scenarios, a11y 0 findings, skins ≥ 7:1. **Not verified on the iPad:** the bar's size and reach with a thumb in both orientations, the native picker wheels for page and piece, a pedal in Performance.
- **Getting started (product owner report 2026-11-23: "do not show again" hid Lacrymosa):** the bundled demo (Lacrymosa) is no longer listed with the user's own scores anywhere (list, search, groupings, sorting). It is only reachable from the "Getting started" card in the library (how to add scores, plus "Try Lacrymosa"). The card and the reader's intro hint share one switch: "Do not show again" in either hides both, and nothing else (the user's own scores stay). About › "Getting started" › "Show Getting started" brings both back (`forget_hints`, `Store::forget_hint`). Tests: `lib_01_first_run_hint_is_remembered_in_the_store` (now also forget), harness `lib_01 Getting started …`, `lib_01 "do not show again" hides only Getting started; About brings it back`, `lib_01 intro hint comes back …`. Harness 50 ok, a11y 0.
  - **Note:** with the demo hidden, a user who dismissed Getting started has no Lacrymosa unless they bring the card back. Their own imported copy of a piece is listed as usual.
- **iPhone (VIEW-08, 2026-11-23, product owner report: practice overlays made the music unreadable; library wobbled sideways):** the app is universal (iPhone and iPad). On a phone (shorter side < 600 pt) the reader is a column: a thin header (back, title, ℹ︎, •••, voices), the music, and a one-row player (play, time, progress, your voice, ⌃). Nothing floats over the notes. ⌃ or the voices button opens the practice sheet (transport, tempo, loop, click, count-in, pitch, follow, Practice/Performance, voice presets, mixer). The header hides while playing (product owner choice). The PDF is fitted to the width and opens at its first system. In landscape only the music shows; a tap shows the header and the row below the music; "Hide controls in landscape" in About (only on a phone): until I tap (default), after 3, 4 or 8 s (product owner choice: configurable). The view switch and Annotate move into ••• on a phone; instructions do not open by themselves on a phone. The library scrolls only vertically (`overflow-x: hidden`, `touch-action: pan-y`) and has smaller margins. iPad layout unchanged.
  - **Tests:** harness `view_08 iPhone: no control covers the music …` (bounding boxes of header, transport, mini player, mixer, performance bar against the music area at 393×852 and 852×393; header fits; view switch in •••; sheet content; header hidden while playing and back on pause; landscape row only after a tap; auto-hide after 4 s; setting in About) and `view_08 iPhone library scrolls only vertically`. Harness 52 ok, a11y 0, skins ≥ 7:1.
  - **Not verified on the iPhone:** the feel of the sheet (no drag-to-dismiss yet: tap × or outside), notch and home-indicator spacing, VoiceOver, performance mode on a phone, the notation (Verovio) view at phone width.
- **iPhone fixes (product owner report 2026-11-23):** "•••" did nothing on the iPhone: the menu opened inside the header, which scrolls sideways on a phone, so it was clipped and covered. It is now a solid full-width panel under the header (glass over printed music is unreadable). A PDF without notes (an imported .4sc) showed a long "PDF only: no notes to play …" text in the bottom bar and the "bars not linked" note on the page; on a phone the bar now holds only the Practice/Performance toggle and the note is not shown. "On My iPad" in Getting started says "iPhone" on a phone. Harness `view_08 …` now also checks that ••• opens a panel that is on top and fully on screen, and that a PDF-only score shows only the toggle and nothing over the music. Harness 52 ok, a11y 0.
- **Swipe at the first and last page (PERF-05, product owner report 2026-11-23, iPhone and iPad):** a swipe past the last page folded the page and then showed the same page again (and the same before the first). The swipe now asks whether there is a page that way: if not, there is no fold, only a short rubber-band pull that springs back, and nothing turns; the release does not count as a tap. Harness `perf_05 …` now checks no fold and no turn before page 1 and after the last page. Harness 52 ok, a11y 0.

- **PLAY-05 chord-written parts split per singer.** `TimedNote` now has
  `chord_index`/`chord_size`; a vocal voice whose onsets are ≥60% k-note
  chords (k = 2, 3) becomes k mixer lines, and `ChannelPlan::channels_of`
  routes a unison note to every line (the audio engine plays all of them).
  Titles naming a layout (STB, SAB, SSA, TTBB) pick roles. Tests:
  `play_05_satb_written_as_chords…`, `play_05_ttbb_chords…`,
  `play_05_stb_and_sab_layouts…`, `play_05_unison_passage…`,
  `play_05_piano_chords_are_not_split`, all pass. Lacrymosa, the SATB chorale
  and three private OMR scores plan the same lines as before. Not verified:
  listening on device, crossing voices inside a chord (always ordered by
  pitch), passages where the chord share varies section by section.
- **Android started (2026-11-26, roadmap phase A).** `gen/android` (Tauri 2, minSdk 26, target 36), package `se.nikielhard.choirbird`. The bundled scores and SoundFont are APK assets; `android_assets.rs` copies them into app data once per app version (test `and_01_bundled_resources_are_copied_once_per_version`). The PDF did not open on Android System WebView 133 (`a.toHex is not a function`: the modern pdf.js 6.5 build calls `Uint8Array.toHex`/`fromBase64`); `pdf.ts` now loads the pdf.js legacy build, which brings polyfills (harness `and_02 the PDF opens on an older Android WebView …`, which strips those helpers in page and worker: failed before, passes now). Launcher icon: an adaptive vector drawn from the `ChoirBird.icon` layers, scaled to the safe zone. Harness 65 OK, a11y 0, skins OK.
  - **Checked on the emulator** (Pixel Tablet, Android 16, WebView 133): library with Getting started, Lacrymosa opens on the PDF, plays through AAudio (cpal) and the cursor follows bar by bar; icon in the launcher.
  - **Not verified:** a real Android device (the product owner's Samsung), audio latency (NFR-01), page-turn fps, sound quality, TalkBack, the back button, insets, files and sharing, background playback, phones. Whether the legacy pdf.js build changes iOS speed was not measured (same rendering code, extra polyfills).
- **Scan to PDF (LIB-12, P1, 2026-11-26, product owner request; camera inside Import per product owner).** Where the device can scan, Import opens a small menu: "From files" and "Scan with the camera" (without a scanner Import goes straight to files, as before). ChoirBird asks for a name first (default "Scan 2026-11-26 18.30"), then shows the system scanner, which finds the page edges and straightens each photo. The pages become one PDF score (`cantor_library::scan`: JPEGs embedded unchanged as `/DCTDecode`, one page per photo at its aspect ratio, long side 842 pt; always a new score, never paired with a same-named MusicXML), which opens in the reader and can then be read by LIB-10. iOS: VisionKit `VNDocumentCameraViewController` through objc2 (`app/src-tauri/src/scan.rs`, VisionKit linked in `project.yml`, camera text in English and Swedish via `InfoPlist.strings`). Android: see ROADMAP phase A (ML Kit licence decision).
  - **Tests:** `lib_12_jpeg_size_is_read_from_the_frame_header`, `lib_12_real_photos_keep_their_size` (two small JPEGs of our own icon in `fixtures/scan`), `lib_12_page_has_the_photos_aspect_ratio`, `lib_12_scanned_pages_become_one_pdf_in_order` (lopdf reads it back), `lib_12_no_pages_or_a_bad_page_is_an_error`, `lib_12_scan_is_saved_as_a_new_pdf_score`, `lib_12_default_name_has_date_and_time`, `lib_12_scanned_pages_arrive_as_base64`; harness `lib_12 scan with the camera from Import …` (no menu without a scanner; menu on top of the cards, closes on a tap outside; cancel at the name or in the camera adds nothing; an error is shown; a scan opens the named score). Harness 66 OK, a11y 0, skins OK. Note: a malformed JPEG stand-in written to disk was quarantined by the Mac's virus scanner mid-test; the file test uses real JPEGs.
  - **Not verified:** a scan on an iPad or iPhone (built for the device only: clippy for `aarch64-apple-ios` is clean, the Xcode project was regenerated, but no device build was run); the camera permission prompt and its Swedish text; how well pdf.js shows large photo pages and how big the PDF gets (about 0.5-1 MB per page expected); LIB-10 note reading on a photographed page.
  - **Android (same day, product owner chose ML Kit):** `ScanPlugin.kt` (a Tauri plugin in the app's package) starts ML Kit's document scanner (full mode, JPEG pages, gallery import allowed) and hands the pages to Rust as base64. If the plugin cannot load, the app starts anyway without a scanner. On the Galaxy S10: `scan_available` is true, the scanner opens, and × returns `null` (nothing added). **Product owner scanned a real page (2026-11-26):** one page, straightened and cropped by ML Kit, 2402×3066 px, PDF 765 KB, saved as "Scan 2026-11-26 19.41"; it opens in the reader on the S10 (first page drawn in about 0.3 s) and is sharp. Bug found: after the scan the phone showed the library instead of opening the new score (the library view had been rebuilt while the scanner was in front, so its own "open" step was lost). Fixed: the backend now announces the scan with `library-changed`, and App opens a single new score as it does for shared files; the harness mock does the same and `lib_12` still passes (66 OK, a11y 0). The fix is installed on the S10 but a second real scan has not been tried.
- **Android audio latency (NFR-01, 2026-11-26, Galaxy S10, Android 12).** The `audio_latency` probe (frames per callback and the platform's predicted output delay, read from the callback timestamps) showed cpal on the deep-buffer mixer: 1144 frames (23.8 ms) per callback and **215 ms** output delay (max 236 ms). cpal only asks AAudio for low-latency mode with its `realtime` feature, now turned on for Android only. After: **96 frames (2 ms)** per callback on the fast mixer, output delay **25.1-25.7 ms** (max 26.6 ms) over three 8 s plays, `underruns=0` in audio_flinger. NFR-01 asks for an output buffer ≤ 20 ms on Android: the buffer is 2 ms, so it is met; the full path to the speaker is about 25 ms (the platform's own figure, not measured with a microphone).
  - **Not verified:** dropouts over a long play or with 64 parts on the S10; latency over Bluetooth or headphones; the delay as heard (no microphone loopback test).
- **Note recognition on Android (LIB-10, 2026-11-26, Galaxy S10).** The `homr` feature now builds for Android: `cantor-homr` linked dynamically against Microsoft's `libonnxruntime.so` 1.31.1 (same version as iOS; `tools/omr/homr_port/fetch_ort_android.sh` checks the AAR's SHA-512; the .so goes in `gen/android/.../jniLibs`, git-ignored), CPU only. PDF pages are rendered at 300 DPI, grey, longest side ≤ 4200 px by Android's PdfRenderer (`PdfPlugin.kt` + `android_pdf.rs`), as `CgPdfPages` does on iOS. The models (123 MB) ride in the APK's assets for now and are copied to app data once (`android_assets.rs`).
  - **Bugs found and fixed:** (1) the asset copy was stamped by app version only, so a build that added the models at the same version never copied them; the stamp now also lists the files (`and_03_a_build_with_new_assets_copies_them_at_the_same_version`, failed before, passes). (2) The web view could ask for a `cantor://` file before setup had finished copying the models, and the handler panicked (`state() called before manage()`); it now answers 503 until setup is done. (3) `peak_memory_mb` read `ru_maxrss` as bytes; on Android it is kilobytes.
  - **Measured on the S10:** the product owner's one-page camera scan (2402×3066) converted in **65 s** (render about 3 s, segmentation and staffs to about 50 s, then the transformer); result 10 measures, two parts (voice, piano), 24 s long; it plays with the cursor on the scan. Memory after the run: 1.1 GB PSS (1.29 GB RSS). Models copied on first start in about 1 s.
  - **Not verified:** whether the notes are right (not compared with the printed music); several pages; Lacrymosa on the S10 against the Mac result; a phone with less RAM (the S10 has 8 GB); NNAPI or XNNPACK acceleration; the Play asset pack; release build size (the debug APK is 610 MB, mostly unstripped debug code).
- **Rename and delete setlists (SET-01, 2026-11-29, product owner request after iOS 1.0.0 (195) was released).** The setlist page has **Rename** (opens with the current name; a blank name is refused) next to **Delete**. Deleting a list that has scores no other list uses asks "Delete the setlist …? N of its scores are in no other setlist. Delete them too?", lists those titles, and offers Cancel / Only the setlist / Setlist and scores (N). Bundled scores (the demo) and scores in any other list are never offered or deleted; a list with none of its own gets the old plain question. The shared UI covers iOS and Android alike. Store: `Store::rename_setlist`, `Store::scores_only_in_setlist`; app: commands `rename_setlist`, `setlist_own_scores`, `delete_setlist { delete_scores }` (deleting a score reuses `delete_score`, so its annotations and practice tracks go too, and other lists keep a placeholder); a new three-button `choose()` dialog in `prompts.svelte.ts`.
  - **Tests:** `set_01_rename_setlist_keeps_its_items_and_persists`, `set_01_scores_only_in_this_setlist_are_offered_for_deletion` (core), `set_01_rename_and_delete_a_setlist_with_only_its_own_scores` (app, real files on disk), `set_01_the_ui_json_reaches_the_commands` (the UI's exact JSON through Tauri's real command layer with the mock runtime; a snake_case `delete_scores` is shown to be ignored, so the camelCase key the UI sends is what deletes), harness `set_01 rename a setlist; delete it and only the scores no other setlist has`, a11y screen `dialog-choice`. Full harness 69 ok, a11y 0.
  - **On the Galaxy S10 (2026-11-29, debug build over the installed app, driven through the real UI with WebView DevTools):** rename saved and shown; deleting a list asked about exactly the one score only it had (a throwaway PDF), "Setlist and scores" deleted that file from disk and kept Lacrymosa and the bundled demo. **Bug found there and fixed:** at phone width (411 px) the setlist action row did not wrap, so forScore, Rename and Delete sat off screen. Now the row wraps and the name takes its own line under 40 rem; harness step checks that every action is on screen at 393 px (failed before the fix). Re-checked on the S10: all four actions on screen. The test data was removed afterwards.
  - **Not verified:** on an iPad or iPhone; VoiceOver/TalkBack reading the dialog; a deleted score that the sync folder brings back from another device.
- **Add scores from inside a setlist (SET-01, 2026-12-05, product owner request).** Before, a score could only be added from its own row (＋ or ⋯ in All scores). The setlist page now has **＋ Add scores** in its bar, and an empty list shows the same button. It opens a picker (`AddScores.svelte`) with the library's own scores, a search over title, composer, arranger and tags, and checkboxes. Picks are numbered and added in the order tapped. Scores already in the list are marked but may be added again (a piece can come twice in a concert). **Import …** in the picker imports files into the library and picks them. The UI is shared, so ChoirBird and ConductorBird both have it; a conductor then publishes as before.
  - **Tests:** harness `set_01 add scores from inside a setlist: search, pick several in order, import new`; a11y screen `add-scores`.
  - **Not verified:** on a device (iPad, iPhone, S10, Mac app); VoiceOver/TalkBack; the iOS file picker from inside the sheet.
- **iOS status-bar tap scrolls to the top (2026-12-05).** The 1.2.4 sentinel (a 1-point scroll view inside the web view) never got the tap. 1.2.5 does it as cordova-plugin-statusbar does: a screen-sized `UIScrollView` behind the web view, scrolled down, whose `scrollViewShouldScrollToTop:` sends `cb-scroll-top` to the page (`scrolltop_ios.rs`, `lib/scrollTop.ts`), installed at launch and again by `scroll_top_ready`. **Verified on the owner's iPhone with 1.2.5 (TestFlight 325), 2026-12-08.** Not tried on an iPad.
- **COND-22 note editing in ConductorBird, and the conductor's tools made visible (2026-12-08, product owner request).** Plan, decisions and what was built: `docs/plans/cond-22-note-editing.md`. ConductorBird edits notes beside the original PDF with a palette and keys (MuseScore, Sibelius, Dorico or Finale style, chosen in Settings › General), with undo, "As it was" and a bar check. A corrected score sent again replaces the members' copy in place and keeps their annotations and settings. A Conductor menu in the menu bar and a conductor row (setlist page, reader) replace tools that were tucked away. Phase 3 the same day: insert a note, add to a chord, remove a note, lyrics (typed note by note) and time signature changes; an edit no longer redraws the screen. Not tried in the Mac app on a real scanned score.
  - **Tests:** core `cond_22_*` (12, cantor-score), library 3, app 3, harness `cond_22 …`, a11y screens `conductor-edit` and `conductor-setlist`.
  - **Not verified:** in the installed Mac app by hand (menu bar, a real edit and its undo), Windows, VoiceOver, the keymaps against the real programs, a member device receiving a corrected score.
- **Low disk space (DATA-04, 2026-12-09, backburner item).** Before a choir set is fetched (`for_set`: twice its size, for the peer-to-peer copy and the library's, plus 100 MB kept free) and before a picked file is imported (`for_import`; a setlist or bundle counts twice), the app reads the free space (`space.rs`: `fs4`; on iOS the "important usage" capacity, which counts space iOS can free on demand) and the rule in `cantor_library::room` decides. A set that does not fit is not fetched, nobody is woken to send it, and the next sync tries again; nothing is half-imported. The refusal `no-room:<needed MB>:<free MB>` is put in words in the user's language (`lib/roomError.ts`), also after the quiet automatic sync at start, which otherwise says nothing of errors; an import no longer blames the file.
  - **Tests:** `data_04_a_set_needs_twice_its_size_and_the_reserve`, `data_04_too_little_space_is_refused_with_needed_and_free_in_mb`, `data_04_unknown_free_space_does_not_block` (library), `data_04_free_space_is_read_on_this_machine`, `data_04_a_set_that_does_not_fit_is_not_fetched_and_says_why` (app, real p2p nodes: no fetch, no wake, no setlist; with room the next sync imports), harness `data_04 …` (sync and import messages in words). Full harness and a11y 0. iOS target compiles (`cargo check --target aarch64-apple-ios`).
  - **Not verified:** on a real nearly full device (iPad, iPhone, S10), that the iOS capacity value is what Settings shows, Android's value against Settings, Windows. A write that fills the disk anyway (another app writing at the same time) still fails with the system's error.
- **ConductorBird as an MSIX for the Microsoft Store (COND-24, 2026-12-12, product owner request; Partner Center identity `HansKstelHrd.ConductorBird`, Store ID 9NSSPNNBM9WR).** `.github/workflows/windows.yml` packs each installer job's exe with `tools/msix/pack.ps1` (manifest `app/src-tauri/msix/AppxManifest.xml`, full trust, `conductorbird://`, file system write virtualization off with `unvirtualizedResources`, Windows 10 2004+) and the `msix-bundle` job makes `ConductorBird.msixbundle` (unsigned, for upload) plus a copy signed with a throwaway certificate. Purchases stay with Stripe (Store policy 10.8.1). Steps for Partner Center: `docs/microsoft-store.md`. Checked: `cond_24_*` 5 tests (manifest vs exe name, link scheme, virtualization, logo sizes, template fields); CI run 49005310105 green; in the Windows 11 Arm VM the test-signed bundle installs per user (`Add-AppxPackage`, version 0.1.82.0, Arm64 picked from the bundle), starts from its Start entry, shows the choir and register made by the NSIS install, and a person added in it is written to the real `%APPDATA%\se.nikielhard.conductorbird\library\Members` (the package's own folder holds only Windows' files). **Not verified:** Store certification (the restricted capabilities need the notes in the doc), an x64 PC, the `conductorbird://` link opened from a browser, uninstalling and reinstalling the package, WebView2 on Windows 10, a ConductorBird privacy page (`/en/conductorbird/privacy` is 404).
- **Leak through the library folder found and closed; settings shared between the conductor's computers (COND-19, 2026-12-12, product owner request).** The library sync copied every file in the library dir, so `.conductor/conductor.json` (settings, choir list, rehearsal secrets), `.conductor/conductor.json.before-keychain` (the old signing seed in plain text) and `p2p/p2p.key` reached the chosen shared folder (on the product owner's Mac: `~/csores`, a local folder that was also a folder choir's folder). Now (`crates/sync`): every top-level dot folder except `.originals` and `.forscore` is private to the computer, and so are `p2p/`, key, database, bookmark and log files, and any JSON file with a secret field (`api_key`, `signing_seed`, `rehearsal_secret`, `device_key`, `seed`, `token` ...); records of them from older apps are ignored (no overwrite, no delete), this device's earlier records are cut from its log and their blobs deleted unless another line needs them. Repair at the next start of a new build (`app/src-tauri/src/exposure.rs`): what state.json says was sent is noted; a leaked p2p key is deleted before the node starts; a signed-in conductor gets a new signing key, swapped at the clearinghouse with `POST /v1/devices/key` (the new key signs `choirbird-key-rotate\n<device>\n<key>`; members trust exactly the listed keys, so nobody joins again), and every server choir a new rehearsal secret (`POST /v1/choirs/:id/rehearsal-secret`); folder choirs are named in a one-time report (their card key cannot be swapped remotely). Shared settings: each computer keeps `.conductor/settings.redb` (redb, private) and writes `cantor-sync/settings/<device>.json` (only by itself); records are `conductor.code_step`, `conductor.qr_join`, `conductor.on_delete` and `published.<setlist>`, last writer wins by hybrid clock; a save stamps only what it changed, so a fresh install's defaults never win; values with a secret field are refused both ways. The note editor's keys stay per computer. Server choirs are fetched again at start and after each library sync. Tests: `cantor-sync` cond_19_private 6 and cond_19_settings 5 (4 of the private ones fail on the old code), app exposure 4 and shared settings 2, `cantor-choir` key swap message, Worker 82/82 incl. 3 cond_19, harness `cond_19 after leaked keys were replaced the library says so once`. Clearinghouse deployed (version fd0731ce). Live on the product owner's Mac (installed build 325cb99, 2026-12-12): the report lists `.conductor` and `p2p`; a new p2p key; the signing key swapped at the clearinghouse; one server choir got a new rehearsal secret; no folder choirs; the report was shown. `~/csores` (no longer chosen as the library folder, so no sync cleans it) was cleaned with `cargo run -p cantor-sync --example purge_private -- ~/csores <device>`: 34 log lines and 34 blobs removed, no file there holds `signing_seed` any more. **Not verified:** a real two-computer sync through a cloud folder, members picking up the swapped key on a phone, the Settings window refreshing while open after a sync (it reads on open). **Open:** settings snapshots are not signed or encrypted yet (product owner: "PKI is our friend", device keys on the clearinghouse); the member register in the library folder is personal data in plain JSON in whatever cloud the conductor chose.
- **Library folder and choir folders kept apart (COND-19, 2026-12-09, product owner request after deciding to keep folder sharing beside peer-to-peer).** ConductorBird's Settings had the private library sync folder and the folder-choir transfer code under General, and a folder field on every choir, so the two kinds of folder were easy to mix up. Now: a pane **Library on your computers** holds only the library folder ("Members never see this folder"); **Choirs** has two sections, *Choirs through ChoirBird* (peer-to-peer, no folder field; an old extra folder is shown with "Stop writing to the folder") and *Folder choirs (without an account)* with their folders, the new-folder-choir form and the transfer code. The backend refuses a library folder that is, holds or sits inside any choir's folder (the conductor's and folder choirs a member joined), and a choir folder in or around the library folder (`cantor_sync::folders_overlap`, links resolved, case ignored; `apart_from_library` / `apart_from_choirs`), worded in sv/en (`lib/folderError.ts`), also in ChoirBird's About and the member's choir dialog.
  - **Tests:** `cond_19_the_library_folder_and_a_choir_folder_must_not_overlap`, `cond_19_a_link_to_the_library_folder_is_the_same_folder` (sync crate), `cond_19_the_library_sync_folder_and_choir_folders_are_kept_apart` (app), harness `cond_19 the library folder has its own Settings pane …` and the updated `cond_07` step, a11y screens `conductor-settings-choirs` and `conductor-settings-library`.
  - **Not verified:** in the installed Mac app by hand, Windows paths, a Unicode name typed by hand vs the same folder picked in the dialog (NFC vs NFD on macOS could miss an overlap).
  - **No folder for a choir through ChoirBird (COND-20, same day, product owner: "Stop writing to this folder" was still unclear).** A choir through ChoirBird travels only peer to peer, and the app keeps its files itself (the peer-to-peer store sits in the app's data folder, `library/p2p`, beside the library). The extra folder a server choir could have before is dropped when the conductor's or member's file is loaded (`ConductorState::load`, `Memberships::load`), publish and rename/delete write a folder only for folder choirs, and setting a folder on a server choir is refused (`conductor_set_folder`, `choir_set_folder`). The UI shows no folder, and no stop button, on such a choir; the member dialog offers "Choose folder" only for folder choirs. Tests: `cond_20_a_choir_through_choirbird_has_no_folder_after_loading` (choir crate), the server e2e now asserts no folder file, harness `cond_19 …` checks no folder and no stop button on a ChoirBird choir. Not verified: a real conductor file from before with such a folder (the migration runs on load; only the test's file was tried).
- **Member register and the Choir menu (COND-23, 2026-12-09, product owner request).** ConductorBird keeps a register of the people in the conductor's choirs: name, part (S1 ... B2; "Sopran 1", "1:a alt", "Tenor II" become codes), phone, email, address, birthday, member since, status, notes. Grouped and counted by part, searchable, a tick for those who joined in ChoirBird, CSV import from Excel (UTF-8 or Windows-1252, semicolon or comma, Swedish or English headings, duplicates left out) and export, "Email those shown" in Bcc. One file per person in the library's `Members/`, so it lives only on the conductor's computers, their private library folder (merged per person) and backups; never on the clearinghouse, in a bundle or a choir folder. Plan: `docs/plans/cond-23-member-register.md`. Product owner, same day: all choir actions go in the menu, not buttons; on 2026-12-10 into the **Conductor** menu rather than a menu of their own. The Conductor menu now also has Choir and Members, Member Register, Send to the Choir, Show Rehearsal Code and Manage Choirs; ConductorBird lost the Choir button in the library header and Send/Choir on the conductor row (ChoirBird keeps its Choir button for joining).
  - **2026-12-10 (product owner):** the choir items moved into the Conductor menu; the register reads Excel workbooks (`.xlsx`, own small reader/writer in `crates/choir/src/xlsx.rs`), saves an Excel or CSV template with a help sheet, and adds the choir's ChoirBird members ("Add the ones who have the app"); setlists are listed under a heading per choir (both editions; ChoirBird by the setlist's origin) and an open setlist shows its choir. Tests: `cond_23_an_xlsx_written_reads_back_the_same_text`, `cond_23_excel_shared_strings_numbers_and_dates_read_as_text`, `cond_23_not_a_workbook_is_an_error`, `cond_23_the_template_imports_nothing_until_filled_in`, `cond_23_people_who_joined_in_the_app_are_added_once_and_linked_by_name`, `cond_23_the_choirs_app_members_go_into_the_register_once`, harness `cond_23 the register: an Excel template, the choir's app members …`. Not verified: a workbook saved by real Excel or Numbers opened and imported, the template opened in Excel.
  - **2026-12-10, later (product owner):** groups besides the voice parts, configurable per choir (board, party committee, section leaders ...; a suggested Swedish/English set), each with its own ordered roles (Chairman, Secretary, Treasurer ...); a role per person per group; choose a group to list its people by role and email them; Excel column "Groups and roles". One file per group in `Members/Groups/`. Tests: `cond_23_groups_have_their_own_roles_and_deleting_one_frees_its_people`, `cond_23_a_groups_column_in_excel_makes_the_groups_and_roles`, app `cond_23_importing_the_same_excel_file_twice_adds_people_once` (groups column, suggested groups once), sync `cond_23_a_person_edited_on_two_computers_merges_per_person` (a group file travels too), harness `cond_23 groups besides the voice parts …`, a11y `conductor-register-groups`. Not verified: groups synced between two real computers.
  - **2026-12-10, afternoon (product owner: "crud on member list and also groups and a groups view"):** the register has a Members | Groups switch and a menu item Conductor > Groups and Roles…. Members rows have Edit and Delete. The Groups view (`RegisterGroups.svelte`) creates, edits and deletes groups and roles, shows each role's holder or "Vacant", adds people with a role, changes a role and takes people out. Suggested groups no longer list "Member" as a role (a person without a role is the member). Harness `cond_23 groups besides the voice parts: a Groups view …` covers every create, read, update and delete; a11y `conductor-register-groups` now opens the Groups view with a group being edited.
  - **Tests:** nine `cond_23_*` in the choir crate (parts, sort, counts, storage, Excel CSV, Windows-1252, export round trip, mailto, not a score), `cond_23_a_person_edited_on_two_computers_merges_per_person` (sync), `cond_23_importing_the_same_excel_file_twice_adds_people_once` (app), harness `cond_23 the choir is in the Conductor menu …`, a11y screen `conductor-register`.
  - **Not verified:** a real choir's Excel file, a register synced between two real computers. (The Conductor menu on Windows was checked by hand on 2026-12-10, see the entry below.)
- **ConductorBird for Windows: installers, tested in a VM (COND-18, 2026-12-10, product owner request).** `.github/workflows/windows.yml` builds two unsigned NSIS installers on every push to main: `ConductorBird-windows-installer` (x64) and `ConductorBird-windows-arm64-installer` (native Arm64, cross-built on windows-latest). Both were installed in a fresh Windows 11 24H2 Arm VM made with VMPal (agent control through its MCP server, `VMPalMachine --mcp-library`): the silent install (`/S`) exits 0, installs per user in `%LOCALAPPDATA%\ConductorBird`, registers an uninstaller and a Start menu shortcut; the Arm64 one installs over the x64 one and its `cantor-app.exe` is ARM64 (PE machine 0xAA64). Checked by hand in the VM: the app starts; the menu bar has File, Edit, Conductor, Window, Help, and the Conductor menu lists every item; Member Register opens; Add person opens a native window; an impossible birthday (31/02/1980) is refused with the message, 17.5.1980 is saved as 1980-05-17; the register updates when the window saves; the Excel template and Export open Windows' Save As and write `.xlsx` files; importing the template works; the register survived the reinstall. Found and fixed: (1) menu shortcuts (Ctrl+Shift+M, F1 ...) did nothing on Windows, because the native menu does not see keys typed into the web view: the page now answers the Conductor menu's shortcuts itself on Windows, for the items the menu has enabled (`conductor.svelte.ts`, no double run if the menu sees them too); (2) person windows carried the whole app menu bar on Windows: removed; (3) Getting started told Windows and Mac users to tap, use AirDrop and the iPad Files app: a `.desktop` wording now wins on Mac and Windows as `.android` does on Android, and the title names the edition; (4) "1 people" in the register count and the group delete question.
  - **Tests:** harness `cond_18 Windows and Mac say Click …`, `cond_18 on Windows the Conductor menu shortcuts work from the page …` (Windows user agent), the cond_23 group delete step now expects the singular.
  - **Checked again in the VM with the Arm64 installer of 2a91c75 (CI):** Getting started says "Getting started with ConductorBird" and "Click Import … or a forScore library" with no iPad lines; Ctrl+Shift+M opens the register; the count says "1 person"; a person window has no menu bar.
  - **Not verified:** Windows on x64 hardware (the x64 installer ran only under emulation on Arm, and only the build of 445fe6a); F1 in a Windows build (only in the harness); a signed installer and SmartScreen (the installers are unsigned); note recognition on Windows (not built there); sync, audio and PDF playback on Windows were not exercised.
- **Help and the introduction (HELP-01..03, 2026-12-09, product owner request).** One text source, `app/ui/src/lib/helpText.ts`, in Swedish and English, chosen by platform (iPad/iPhone, Android, Mac, Windows) and edition: 10 topics in ChoirBird, 16 in ConductorBird. The sync topic is honest per platform: on iPad iCloud Drive is recommended, Dropbox works when the folder is kept offline, Google Drive only fetches files when opened and is not reliable; Android has no folder sync yet and moves the library with a backup file. `Help.svelte` (a pill in the library header) lists and searches the topics; `Tour.svelte` is the five-step first-run introduction with a spotlight on Import, the scores, Setlists, the choir and Help (hint `tour`, shown once, restartable from Help, keyboard only works, reduced motion honoured). ConductorBird on a Mac also gets a Help Book: `tools/helpbook.mjs` writes `ConductorBird.help` (en.lproj, sv.lproj, `hiutil` index) into the app and `tools/conductor.sh` names it in Info.plist; Help > ConductorBird Help (Cmd+?) opens it in Help Viewer, falling back to the in-app help when the book is missing (a dev run); on Windows the same item (F1) opens the in-app help. Help > Show Introduction restarts the tour.
  - **Tests:** harness `help_01 …` (topics per edition, search, the sync text on Mac, iPad and Android, Swedish), `help_02 …` (five steps, spotlight on each target, keyboard, once only, restart from Help), `help_03 …` (the Help Book in both languages, every topic linked, search index, Mac sync text); a11y screens `help` and `tour`, 0 findings.
  - **Fix after 1.2.6 (owner, iPhone with many scores):** step 2 lit the whole score list, so the spotlight filled the screen and the glass card sat see-through over the scores. It now points at the first score only, the spotlight is clipped to the screen, the card is solid, and when there is no room beside the spotlight it goes to the bottom of the screen. Harness `help_02 on an iPhone with many scores …` (390×844, 44 scores) failed before (spotlight 4310 px) and passes now.
  - **Not verified:** the tour on a real iPad, iPhone and Android phone (layouts there were only emulated), VoiceOver and TalkBack reading the tour, Windows F1, the Help Viewer search by hand beyond opening the book in the installed app.
- **Android: keep the library safe (DATA-01, 2026-11-30, after the product owner lost his S10 library).** A test-link (internal app sharing) build is signed by Google with another key, so it cannot update the Play build; uninstalling to install it deleted the whole library, which lives inside the app. Now: (1) **Back up** on Android opens the system "Save to" screen (`ScanPlugin.saveFile`, `ACTION_CREATE_DOCUMENT`), so the backup lands in Google Drive, Downloads or wherever the user picks, outside the app. Before, Android wrote it inside the app (deleted with it) and the share step did nothing. (2) The library shows a reminder on Android ("Your scores are only in ChoirBird on this device …", Back up now / Later) when the user has own scores and no backup yet, or a month after the last backup if scores were added; Later hides it for 7 days (`lib/backupNudge.ts`). (3) About hides "Sync between devices" on Android: there is no folder picker there yet, so the button did nothing. (4) `android:allowBackup="false"`: Google's automatic app backup holds at most 25 MB, so a library with PDFs was never really backed up; the user should not count on it. Tests: harness `and_07 …` (reminder, cancelled save keeps it, saved backup hides it across a restart, Later = 7 days, no sync section, the rule). Android debug build compiles (Kotlin + Rust). **Not verified:** the save screen on a real phone (S10, Sony), saving into Google Drive, restoring that file. Folder sync on Android (a Storage Access Framework tree) is still to do.
- **ConductorBird and the choir link (COND-01..08, 2026-11-30, product owner request).** Design and API: `docs/conductorbird.md`.
  - **Editions.** One codebase. The `conductor` cargo feature plus `tauri.conductor.conf.json` builds ConductorBird (`se.nikielhard.conductorbird`, `tools/conductor.sh dev|build`). Without it the app is ChoirBird. ChoirBird **hides instructions and rehearsal notes** unless the setlist came signed from a conductor (it has an `origin`), and it has no editor for them; the backend enforces this too (`set_instructions` refused, `save_setlist` keeps the stored conductor content).
  - **Rehearsal notes.** Dated notes per setlist, optionally for some parts, newest first; written in ConductorBird, read in ChoirBird.
  - **Instructions and notes per set and score (SET-03, COND-01, 2026-12-01, product owner request).** A setlist holds its own instructions per score (`Setlist.score_instructions`), so the same score can say different things in two sets; ConductorBird edits from the reader go to the set the score was opened from (outside a set: the library-wide ones). The bundle carries the set's instructions (old sets fall back to the library-wide ones) and import writes them into the received setlist only, never over the member's own. A rehearsal note can be for one score of the set ("For" picker); its score id becomes the bundle name on export and the member's id on import (a missing score makes it a whole-set note). Opened from a set, the reader's instructions panel shows that set's instructions for the score, its notes for that score and the whole-set notes. Tests: `set_03_per_set_instructions_land_in_the_imported_setlist_not_global`, `set_03_same_score_in_two_sets_keeps_two_instructions`, `set_03_old_sets_export_the_global_instructions`, `cond_01_note_score_ids_are_remapped_both_ways`, harness `cond_01 set_03 a ConductorBird note for one score shows at the member in that set`. **Not verified:** a real publish and receive between two devices; VoiceOver on the new picker and panel section.
  - **Publishing.** The conductor signs the bundle (Ed25519 over the sha256 of `manifest.json`) and sends it to the Cloudflare Worker clearinghouse (`server/clearinghouse`, D1 + R2) and/or writes it to a shared Dropbox/Google Drive folder. Members verify the signature against the conductor key they got when joining; a republished version replaces the old set and reuses identical files.
  - **Joining.** The conductor makes an invitation; the email (opened with `mailto:`) carries only the link, and the password or the rehearsal code (TOTP, RFC 6238, shown big on screen) is given separately. The conductor can revoke members and delete invitations.
  - **Tests:** core `cantor-choir` (TOTP RFC vectors, signing, client against a fake transport, folder sync) and `cantor-library` (rehearsal notes, re-import with origin); Worker 30 Vitest tests; `cond_06_publish_join_pull_revoke_end_to_end` against a real `wrangler dev` (`tools/choir_e2e.sh`, passes); UI harness `cond_01`, `cond_02`, `cond_05`, plus `set_03`/`set_04` now run as ConductorBird and a signed set.
  - **Without a server (2026-11-30, after the product owner started ConductorBird and had no server to connect to).** A choir can now live in a shared folder only: ConductorBird writes a choir card (`ChoirBird choir.json`, public key, no secrets) into the Dropbox/Drive folder and the signed sets beside it; ChoirBird joins with "Join through a shared folder" and both show a check code (key fingerprint) to compare. No invitations, rehearsal code, member list or removal in this mode. Tests: `cond_07_folder_only_choir_card_join_and_sync_without_server`, `cond_07_bad_choir_cards_are_refused` (core), `cond_07_folder_only_publish_and_join_without_a_server` (app, with a transport that fails on any network call), harness `cond_07 without a server ...`.
  - **Clearinghouse live and invitation codes (2026-11-30).** The folder way failed on the product owner's iPhone (same Google Drive account as the Mac; cause not found). So the Worker is deployed on the product owner's Cloudflare account (free plan) at `https://choirbird-clearinghouse.hans-hard.workers.dev`, with bundles in KV (R2 is not enabled there). Invitations now carry a typed **invitation code** (`POST /v1/redeem`); the email and the join page tell people without ChoirBird to install it first. ConductorBird fills in the server address. Tests: Worker 33 (incl. `cond_05 the invitation code joins like the link, typed loosely`, `... locks after five wrong secrets`, `cond_06 without R2 the bundles live in KV`), `cond_06_publish_join_pull_revoke_end_to_end` with a typed code against `wrangler dev` **and against the live server** (its test rows deleted afterwards), harness `cond_05` with a code.
  - **iOS (1.1.0, build 223, 2026-11-30, uploaded to TestFlight).** On iPad and iPhone the member chooses the choir's folder with the Files folder picker (Dropbox and Google Drive appear there); it is kept as a security-scoped bookmark (`bookmark:<base64>`) and resolved at each sync. **Not verified on a device:** the picker, reading a Dropbox or Google Drive folder whose files are not downloaded yet, and whether the bookmark survives an app update.
  - **Open in the app, Mac build, Keychain (2026-11-30).** The join page has an **Open in ChoirBird** button (`choirbird://join?server=…&invite=…&token=…`, built in the page from the URL fragment, so the token still never reaches the server). ChoirBird registers the `choirbird` scheme (tauri-plugin-deep-link; Mac, iOS, Android); ConductorBird does not. A link opened before the web view is ready is kept (`PendingLink`) and taken once; the choir dialog opens with it filled in, and the member types the password or rehearsal code. `tools/conductor.sh build|install` builds ConductorBird with note recognition and signs it (Developer ID if present, else Apple Development, else ad hoc; only Developer ID can be notarized for other Macs, and this Mac has none). On a Mac the conductor's API key and signing seed now live in the login Keychain; `conductor.json` keeps the marker `keychain`, and an older file is moved over only after the Keychain gives the secrets back. If the Keychain does not answer, signing fails instead of making a new key. Worker tests now give the test Worker an R2 bucket (the live one has only KV), which fixed 3 failing tests. Tests: `cond_05_opened_invite_link_waits_for_the_ui_once`, `cond_04_conductor_secret_round_trips_through_the_keychain` (ignored, real Keychain, passed by hand), Worker 33/33 incl. the page's open link, harness `cond_05 the join page opens ChoirBird with the invitation filled in`. **Not verified:** the link opened from Mail or Safari on an iPhone, iPad or Android (needs a new build there); the Worker change is not deployed (live page has no button yet); notarization.
  - **Conductor plans (COND-09, 2026-11-30).** The owner's email has a free plan that never ends (`0003_entitlements.sql`); others get a year per purchase. Purchases are **simulated** (receipt `simulated`, only for emails in `SIMULATED_PURCHASES`); App Store and Play receipt checks are not built. A connected ConductorBird shows a "Conductor plan" section from `GET /v1/plan`: no end date, the end date, a warning 30 days before the end, ended, or "connected with a registration code", plus "Renew for a year (test)". New icon for ConductorBird (`tools/icons/conductorbird.svg`, `app/src-tauri/icons-conductor/`). Tests: Worker 37/37 incl. `cond_09 a conductor sees its plan ...`; core `cond_09_my_plan_is_read_with_the_key`; harness `cond_01 cond_09` renews. Worker deployed. **Not verified:** real store purchases; the plan section against the live server in the Mac app; the new icon in the Dock (not rebuilt yet).
  - **Code interval, QR join, Settings (COND-10/11/12, 2026-12-01).** The product owner found the rehearsal code awkward. The conductor now chooses **30 s, 1 min or 3 min** per code (all their choirs; `PUT /v1/choirs/:id/settings`, migration `0004_code_step.sql`; the server checks codes with that step). Beside the code ConductorBird shows a **QR code**: a join pass `v1.<choir>.<exp>.<sig>` signed with the conductor's Ed25519 key, valid until one interval after it changes (the server refuses more than two intervals + 60 s ahead). A phone camera opens `https://<server>/p#<pass>`, the page opens ChoirBird (`choirbird://pass?...`), the singer types name and part (`POST /v1/pass-join`), and the roster shows "by QR code". The code screen no longer announces a number every second: a countdown bar moves and screen readers hear only a new code; "Show on screen" puts code and QR full screen for the room. **Settings window** (Mac app menu ConductorBird > Settings…, Cmd+comma, as in every Mac app; no button in the app): searchable sidebar (General, Account and plan, Choirs, Rehearsal code), grouped rows, changes apply at once; connecting, plan, making choirs and folders moved there from the choir dialog. Tests: Worker 41/41 (`cond_10 ...`, `cond_11 a signed pass joins ...`, `... expired, far-future, forged and foreign passes are refused`, `... the pass page ...`); core `cond_10_codes_follow_the_chosen_step`, `cond_10_room_code_uses_the_chosen_step`, `cond_11_join_pass_verifies_only_with_its_conductor_and_text`, `cond_11_room_code_carries_a_signed_pass_and_a_qr_code`, `cond_11_pass_links_round_trip_and_bad_ones_are_refused`, `cond_10_cond_11_step_and_pass_join_send_the_contract`; app `cond_11_opened_qr_pass_waits_for_the_ui`; harness `cond_01 cond_09 cond_10 cond_12 ...`, `cond_11 a singer scans the room QR code ...`. Deployed. **Seen by the product owner (2026-12-01):** scanning the QR code with a phone camera opens the pass page with the store links and "Open in ChoirBird". **Not verified:** the hop from that page into ChoirBird and the join on a phone (needs a ChoirBird build with COND-11), the Settings window with VoiceOver, ConductorBird rebuilt with it; anyone who photographs the QR code can join within its few minutes (the conductor can remove them; no rate limit yet).
  - **Lemon Squeezy plans and the trial (COND-14, 2026-12-01).** Product owner decision: conductor plans are sold through Lemon Squeezy (merchant of record, handles VAT), outside the App Store: 3 months free, then €9.95 a month or €95 a year; the owner's `owner_free` plan stays free forever. A new email that connects without a code gets one 90-day trial (source `trial`, migration `0005_lemonsqueezy.sql`, additive); never a second. `GET /v1/checkout` returns the hosted checkout URL with the email prefilled and in custom data (503 `not_configured` until the store vars are set); `POST /v1/lemonsqueezy/webhook` checks `X-Signature` and keeps `expires`, subscription id, status, monthly/yearly and the customer-portal link (`src/lemon.ts`). Settings > Account and plan shows trial days left, monthly/yearly plan and renew/end date, "Subscribe monthly €9.95" / "Subscribe yearly €95" (prices formatted for the language) opening the browser through a new `open_url` command (https lemonsqueezy.com only), "Manage subscription" and "Refresh". The pre-connect "Buy conductor plan (test)" button is removed; "Renew for a year (test)" shows only when the server says simulation is allowed for the email. Owner setup steps were in `docs/lemonsqueezy.md` (replaced by `docs/stripe.md`, COND-15). Tests: Worker 50/50 incl. 8 `cond_14 ...`; core `cond_14_checkout_reads_the_url_and_plan_has_the_subscription`; harness step `cond_01 ... cond_14` (mock). Worker deployed and migration applied remotely; live `/v1/checkout` answers 503 `not_configured` and an unsigned webhook 401. **Not verified:** no Lemon Squeezy store, product or webhook exists yet (owner's task), so no real checkout, payment or webhook delivery has been tried; the payload field names follow Lemon Squeezy's documented webhook format but were not checked against a real delivery; the browser opener on iOS (only macOS opens URLs); the plan pane with VoiceOver. **Ended plans (bead cb-nca, 2026-12-01):** publishing a set and creating invitations now answer 402 `plan_ended` when the conductor's plan has ended (owner plan and registration-code accounts exempt); members keep reading published sets; ConductorBird shows a clear sv/en message (`lib/choirError.ts`). Tests: Worker `cond_14 an ended plan cannot publish or invite; members still read; ...`, harness step (mock refusal then publish).
  - **Stripe Managed Payments replaces Lemon Squeezy (COND-15, 2026-12-01).** Lemon Squeezy shuts down 2027-03-31 (bought by Stripe). Same product (our 90-day trial once per email, no Stripe trial; €9.95/month, €95/year; `owner_free` never changed; ended plan -> 402 `plan_ended`; simulation unchanged). Worker (`src/stripe.ts`, no SDK, WebCrypto): `POST /v1/checkout` creates a fresh Checkout Session (`mode=subscription`, `managed_payments[enabled]=true`, price var, `customer_email` or the stored customer, `client_reference_id` conductor id or email, email in metadata and subscription metadata, success/cancel on the Worker's new sv/en `/checkout/done|cancel|return` pages), 503 `not_configured` without key/prices, Stripe errors -> 502 `payment_provider`; `POST /v1/stripe/webhook` verifies `Stripe-Signature` (constant time, 5 min tolerance), handles `checkout.session.completed` and `customer.subscription.created/updated/deleted`, once per event id (`stripe_events`), drops older events; `POST /v1/billing-portal` makes a customer portal session. Migration `0006_stripe.sql` (additive; 0005 LS columns stay readable; source `stripe`). Lemon Squeezy code and vars removed. Rust client `checkout(key, ..)` (POST) and `billing_portal`; Tauri `conductor_billing_portal`; `open_url` only checkout.stripe.com, billing.stripe.com, link.com, app.link.com. Settings > Account and plan: Stripe plan text, cancel-at-period-end end date, past-due alert, Manage subscription via the portal; sv/en strings. Test-mode product `prod_VjKgvgvto2fVTX` (tax code `txcd_10103000`) and prices in `wrangler.jsonc`. Tests: Worker 55/55 incl. 12 `cond_15 ...` (fetch to api.stripe.com mocked); core `cond_15_checkout_and_portal_post_with_the_key_and_plan_has_the_subscription`, `cond_15_only_stripe_and_link_pages_may_be_opened`; harness step `cond_01 ... cond_15`. End to end locally: Stripe CLI (sandbox) accepted our exact Checkout Session params with Managed Payments enabled; `stripe listen` -> `wrangler dev`: real signed `customer.subscription.created` (yearly price) gave source stripe, period yearly, expires period end + 2 days; `cancel_at_period_end=true` set expires to the period end; cancel ended the plan now; all 200. Docs: `docs/stripe.md`.
  - **Live test-mode run (COND-15, deployed Worker, owner's test secrets):** new conductor -> `POST /v1/checkout` -> Stripe Checkout (Managed Payments) paid with card 4242 in WebKit -> landed on the Swedish thank-you page; `checkout.session.completed` and `customer.subscription.created` arrived signed; `GET /v1/plan` = source stripe, monthly, active, expires period end + 2 days, manage true; `POST /v1/billing-portal` opened the Stripe portal showing 'ConductorBird plan 9,95 € per månad', card 4242, next billing 1 Jan 2027. The owner's test endpoint first lacked the subscription events; they were added with the Stripe CLI and the event resent.
  - **Not verified (COND-15):** live mode, Managed Payments activation for live, real VAT and payouts; the Link account flow (link.com) for managing purchases; cancel/switch inside the portal UI (cancel and cancel-at-period-end were checked through the API with `stripe listen` locally); the app's Subscribe / Manage buttons against the real Worker on a device (harness uses a mock).
  - **Not verified:** the Worker is not deployed (no Cloudflare account under the firm yet); no real email was sent; not tried on an iPad, iPhone or Android phone, nor with VoiceOver/TalkBack; the ConductorBird Mac bundle is signed for this Mac only (no Developer ID); the shared-folder path was only tested with local folders, not with Dropbox or Google Drive syncing.

## 8. Future features (parked)

- **Server-side OMR** (decision 2026-11-22: parked until the app earns money; containers cost). A plain Cloudflare Worker cannot run it (Audiveris needs Java, Tesseract and a few GB of RAM). Plan when revived: Worker as the front door, Cloudflare Containers (standard-2/3, linux/amd64 image with Audiveris, Tesseract swe+eng, the Python cleanup tools) behind it; app uploads PDF/.4sc, polls a job id, receives MusicXML plus the measure map (`<name>.measures.json`). Audiveris stays a separate AGPL process, as today. Rough estimate, not measured: about 1 cent per score on Containers pricing; cold start with a 1-2 GB image unmeasured. Until then OMR runs on a desktop (`cantor-omr`, `export_pdf_maps`) and scores come into the app as MusicXML + PDF.
- **Sung voices** (see section 7): parked.
