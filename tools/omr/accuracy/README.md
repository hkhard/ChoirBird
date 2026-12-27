# How often is note reading wrong, and can it tell?

Measured 2026-12-26 on a Mac with `crates/homr`. This decides how the app
should mark bars it doubts (LIB-10). The sections up to
"Faults found and fixed" are from before the repair; [the repair](#repair-of-bars-that-do-not-add-up) came the same day.

## Answer

- **Clean pages and scans:** open scores (one staff per voice) have under 1%
  wrong bars. Closed scores (two voices per staff) have about 10%.
- **Photos:** 6% wrong bars in open scores, 25% in closed scores.
- **The doubt rule finds most wrong bars but misses its target**: 88.5%
  against the wanted 95%. It marks 8.7% of the right bars (wanted: at most 10%).
- **On real choir sheets the rule marks about half of all bars.** Marking alone
  is not enough there: repair has to come first.

## Final test: 40 pieces the rule had never seen

Bach and Palestrina, 144 pages. A bar counts once per staff, and it is right
only when every note has the right pitch, start and length.

| Pages | Bars | Wrong, open | Wrong, closed | Wrong bars marked | Right bars marked |
|---|---|---|---|---|---|
| Clean | 1872 | 7 of 1304 (0.5%) | 58 of 568 (10.2%) | 56 of 65 (86.2%) | 4.9% |
| Scan | 1876 | 12 of 1308 (0.9%) | 59 of 568 (10.4%) | 53 of 71 (74.6%) | 4.1% |
| Photo | 1872 | 79 of 1304 (6.1%) | 143 of 568 (25.2%) | 208 of 222 (93.7%) | 17.8% |
| All | 5620 | | | 317 of 358 (88.5%) | 8.7% |

Today's check in the app ("the bar does not add up") marks 65.6% of the wrong
bars and 14.5% of the right ones, so the new rule is better on both.

**The rule:** doubt a bar when the voices in its system are not equally long
there, or when the decoder's lowest probability in it is under 0.75. (A sure
decoder says about 0.90, not 1.)

**How it was fixed before testing:** the limit was chosen on a tuning set. The
first unseen set gave 94.3% and 14.0%. One missed bar line marked a whole
page, so the comparison now stays within a system. Commit `3976498` froze that
before the final set was read. Moving the limit does not reach 95%: at 0.87 it
finds 92.2% and marks 16.9% of the right bars.

**What it misses:** mostly notes the decoder is sure about, such as a wrong
semitone in a bar with the right length.

## Real choir sheets: 23 pages

There is no answer key for these, so this shows only how much gets marked.

- 18 pages could be judged: 270 of 514 bars marked (53%), from 0% to 97% a page.
- 5 pages could not be judged. On 4 of them the staves themselves were put
  together wrongly. No bar mark helps there.

## Faults found and fixed

- One real page crashed the reader: two staves were found on top of each other
  (`lib_10_a_staff_inside_another_still_gives_a_strip`).
- A crash stopped the app's reading queue until restart, with the score stuck
  as busy (`lib_10_a_crash_while_reading_fails_the_job_and_the_queue_goes_on`).
- A repeat sign at the start of a line added an empty bar, so all later bar
  numbers were one off. The end sign of a one-bar repeat was lost
  (`lib_10_a_repeat_at_the_start_of_a_line_adds_no_empty_bar`).

The table above is from before the repeat fix. It affected one piece of the
final set, `bwv328-open`. Read again after the fix, its clean and scan pages
have no wrong bars.

## Staves put together as printed

The 4 pages above that were really wrong (the fifth, a piano introduction, was
right; our count was not) now group as printed, and so do the other 19:

- **Open books.** A wide page with two columns of staves is read as two pages
  (`crates/homr/src/spread.rs`).
- **The start line.** The line down the left end of a system joins its staves,
  also where homr missed the bracket. It covered at least 0.91 of the way
  inside a system and at most 0.37 between two (`staffs/start_line.rs`).
- **Punched holes.** Rows with part of that line are joined when they make up a
  system as large as another on the page.
- **Changing systems.** Parts follow their staves when a page has a piano and
  the number of voices changes.

## Repair of bars that do not add up

In a bar where a voice comes too early or late, or the length is wrong, the
same decoder searches for its likeliest reading that fits
(`crates/homr/src/repair.rs`). It costs about 1 s a page on a Mac on
these pages, and about 10 s a page on the real sheets, where more bars need it.

**Test on 40 new pieces**, never seen before the repair was frozen (`3aa1cd3`).
Pages 147, bars 5454:

| Pages | Wrong bars before | after |
|---|---|---|
| Clean, open | 6 of 1232 (0.5%) | 6 (0.5%) |
| Clean, closed | 43 of 586 (7.3%) | 34 (5.8%) |
| Scan, open | 0 of 1232 | 0 |
| Scan, closed | 38 of 586 (6.5%) | 28 (4.8%) |
| Photo, open | 79 of 1232 (6.4%) | 51 (4.1%) |
| Photo, closed | 91 of 586 (15.5%) | 61 (10.4%) |
| All | 257 (4.7%) | 180 (3.3%) |

That is 30% fewer wrong bars: 82 repaired and 5 right bars broken, all 5 in
photos.

Afterwards one rule was added: the search may not turn a note into a grace
note, which takes no time and makes any bar fit. The figures above did not
change (the set was no longer unseen then).

**The old doubt rule** found 75.6% of the wrong bars that were left and marked
9.4% of the right ones. Part of that was the test, not the reader:

- One piece (bwv4.8) is typed in with a key signature in one staff only, which
  no choir sheet has. It gave 19 of the 44 wrong bars the rule missed.
- The page maker trimmed a short last page to its few bars, so it was blown up
  far beyond any real page. The app does **not** miss such pages, as an earlier
  version of this text said: at sheet size, all 7 pages tried are read.

The page maker no longer does either.

## Which bars to check

`crates/homr/src/doubt.rs` doubts a bar of a staff when

- its rhythm does not agree with itself, with the other staves, or with the
  usual length of a bar, or
- the decoder was unsure of a symbol in it. Each kind has its own limit: a sure
  decoder says 0.90 for a rhythm but over 0.999 for a pitch, or
- the clef, key or time of the line was unsure.

**Test on 40 new pieces**, never seen before the rule was frozen (`56aea03`).
Pages 138, bars 5244, after the repair (which took the wrong bars from 199 to
121):

| Pages | Wrong bars marked | Right bars marked |
|---|---|---|
| Clean | 21 of 24 (87.5%) | 3.4% |
| Scan | 12 of 12 | 3.2% |
| Photo | 83 of 85 (97.6%) | 19.8% |
| All | 116 of 121 (95.9%) | 8.6% |
| Wanted | 95% | at most 10% |

The old rule gives 94.2% and 8.9% on these pages, so most of the gain over
75.6% comes from the corrected test pages.

Afterwards one thing was corrected: a whole rest fills the bar in any time, so a
silent bar in 3/2 is no longer doubted. The figures above did not change (the
set was no longer unseen then).

**Real sheets** (22 different pages): 251 of 727 staff bars are marked (35%), and
149 of 292 bars have a mark in some staff. So the conductor has about half of the
bars to look at there. How many of the marks are right is not known, as there is
no answer key.

**Real sheets** (22 different pages): bars whose rhythm cannot be right fell
from 109 to 55 of 388. There is no answer key, so a bar that adds up can still be wrong.
Looked at by eye: on clean prints the new rhythms match the page; on one worn
old print some are guesses.

## Not verified

- Scans and photos are made from clean pages by `make_pages.py`. They are not
  real camera pictures.
- Only Bach and Palestrina, engraved by one program. No lyrics, ties, slurs or
  dynamics were judged.
- Not measured on an iPad: neither the accuracy nor the time of the repair.

## Run it again

```sh
python tools/omr/accuracy/make_pages.py OUT      # needs music21, verovio, OpenCV
cargo build --release -p cantor-homr --examples
STRIPS=S READ_ONCE=1 target/release/examples/read_scored OUT/*.png   # about 12 s a page
target/release/examples/repair_try S FIXED OUT/*.read.json           # the repair
python tools/omr/accuracy/compare.py OUT
python tools/omr/accuracy/test_compare.py        # tests of the comparison
```
