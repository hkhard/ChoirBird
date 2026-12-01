# LIB-15: bar cursor on PDFs read by on-device note recognition (plan, 2026-12-01)

Status: proposal. Product owner asked for "a walking indicator of which bar
we are on in PDF converted scores, as with MXL files", and whether a
30-100 % sensitivity setting makes sense.

## What exists

- The PDF cursor (LIB-05) already works whenever a `<stem>.measures.json`
  exists: one box per written bar, as page fractions. It comes from
  Audiveris (`crates/omr/src/measure_map.rs`) or from a MusicXML's own page
  layout (`cantor_score::layout_measure_boxes`). It travels with sets.
- homr (the on-device reader, `crates/homr`) writes **no** measure map. It
  knows, per page, each **system** exactly (staff grid: x range, y of every
  line, `staffs::detect`) and, per staff, the **sequence** of symbols with
  `barline` tokens, so it knows how many bars each system has. It does not
  know the **x** of each barline: the transformer reads a strip left to
  right without coordinates.

So the line (system) is known for sure; where inside the line each bar
starts is the hard part.

## Approach: exact systems, measured barlines, honest fallback

1. **Systems and bar counts** (certain): from homr's systems and the
   barline tokens. Bars are numbered in reading order across systems and
   pages, the same order homr writes `<measure>`s, so box i = measure i
   (as for Audiveris).
2. **Barline x positions** (measured): inside each system box, find
   vertical strokes that span the full height of every staff of the system
   (classic image step on the already cleaned page: column ink runs of the
   staff height, thin, not attached to noteheads; stems are shorter than
   a staff span and sit at a notehead). That gives candidate barlines.
3. **Match** candidates to the bar count of the system:
   - count equal → **exact**: boxes between consecutive barlines.
   - otherwise → **estimated**: split the system width (after the clef/key
     area, i.e. from the first note) in proportion to each bar's duration
     and note count from the MusicXML, snapping to any candidate within a
     small distance.
4. Each box gets `"source": "homr"` and `"fit": "exact" | "estimated"`.
   Written to `<stem>.measures.json` when the PDF is read, so sets, the
   cursor, auto page turn and bar-by-bar tapping (PERF-06) work unchanged.
5. **Display**: an exact box is drawn like today. In an estimated system the
   cursor shows as a band over the **whole system** plus a softer marker at
   the estimated bar, so a wrong estimate never points confidently at the
   wrong bar. Page turns use systems only, so they stay right even when the
   bar estimate is off.

## The setting: on/off, not a percentage

A 30-100 % slider asks the singer to tune a number with no visible meaning
and gives no real control: the reader has no calibrated probability for a
bar position, only "barlines matched" or "did not". Recommendation:

- **Settings > Reading: "Show bar position on PDFs read by ChoirBird"**,
  on by default. Off shows only the line (system) band.
- Accuracy is handled per system automatically (step 5), not by the user.
- If testers want more, a later three-way choice ("bar", "line", "off") is
  still simpler than a slider.

## Tests first

- `lib_15_systems_and_bar_counts_from_homr_tokens` (synthetic page, 2
  systems, known bars).
- `lib_15_barlines_found_on_clean_page` (fixture drawn by script in
  `fixtures/omr/barlines/`: barlines, stems, a repeat sign, a grand staff).
- `lib_15_count_mismatch_falls_back_to_estimate`.
- `lib_15_measure_boxes_match_measure_count` (box count == MusicXML
  measures; else no map is written, as today for Audiveris).
- `lib_15_lacrymosa_bars_within_tolerance` (Lacrymosa PDF vs the layout
  boxes from its MusicXML as ground truth: share of exact systems and
  mean x error, numbers written to plan section 7).
- App: `lib_15_cursor_on_homr_pdf` (backend command returns the map).
- Harness: `step('LIB-15 …')` estimated system shows a line band; setting
  off hides the bar marker; a11y 0.

## Order and size

1. homr: export systems + bar counts; barline finder; matcher; write map
   (most of the work, about a day with fixtures).
2. App: pass `fit` through; PdfView draws the band for estimated systems;
   setting in i18n sv/en.
3. Measure on Lacrymosa, Olaf, the Anchor Song, the Kunglilje scan; record
   exact-share per score.

Not covered at first: phone photos (curved pages; systems still work),
multi-rests and repeats drawn as one bar, VoiceOver for the band.
