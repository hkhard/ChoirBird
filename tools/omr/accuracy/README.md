# How often is note reading wrong, and can it tell?

Measured 2026-12-26 on a Mac with `crates/homr`. This decides how the app
should mark bars it doubts (LIB-10). No app change is made yet.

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
- On 5 pages the staves themselves were put together wrongly, mostly where the
  number of staves changes between systems. No bar mark helps there.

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

## Not verified

- Scans and photos are made from clean pages by `make_pages.py`. They are not
  real camera pictures.
- Only Bach and Palestrina, engraved by one program. No lyrics, ties, slurs or
  dynamics were judged.
- Not measured on an iPad.

## Run it again

```sh
python tools/omr/accuracy/make_pages.py OUT      # needs music21, verovio, OpenCV
cargo build --release -p cantor-homr --example read_scored
READ_ONCE=1 target/release/examples/read_scored OUT/*.png   # about 15 s a page
python tools/omr/accuracy/compare.py OUT
python tools/omr/accuracy/test_compare.py        # tests of the comparison
```
