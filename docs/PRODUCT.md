# Product

Draft, 2026-12-26. Lines marked **CHECK** are guesses for the product owner
to confirm. Requirements with ids are in the PRD, and status is in
`docs/IMPLEMENTATION_PLAN.md` section 7.

## Who it is for

- **ChoirBird (free): the choir singer** who wants to learn their own part at
  home from the score they already have. iPad first, then iPhone, Android,
  Mac and Windows.
- **ConductorBird (paid plan): the conductor** who sends signed setlists,
  instructions and rehearsal notes to the choir, corrects misread notes and
  keeps the member register. Mac and Windows.
- **BandBird** is a later sister app. Only its groundwork exists.

## What matters most, in order

**CHECK** the order. The items come from the PRD and the project rules.

1. **The music is right.** The original PDF is the truth, and every part
   plays the correct notes at the correct time.
2. **It never lets a singer down in rehearsal.** It works offline, opens
   quickly, and loses no annotations or settings.
3. **A choir can start without help.** Joining takes an invitation code and
   one more step, in Swedish or English.
4. **Everyone can use it.** WCAG 2.2 AA in all three themes.
5. **The conductor's work reaches everyone,** including renames, deletions
   and corrected scores.

## How it earns money

ChoirBird is free and open source (AGPL-3.0). ConductorBird has a 90-day
free trial, then costs EUR 9.95 a month or EUR 95 a year through Stripe
(`docs/stripe.md`). When a plan ends, members can still read their sets.

**CHECK:** `docs/ROADMAP.md` still lists taking payment as held back until
the firm exists, while the git log for 2026-12-13 says Stripe is live. One of
them needs updating.

## Not now

- Sung lyrics: parked on 2026-11-22 ("barely passable").
- Following a live performance by microphone.
- Direct Dropbox or Google Drive sign-in. Shared folders work through the
  services' own apps.

## How we know it works

- PRD targets: at least 98% of the test scores import, engrave and play
  without error, and at least 99.8% of sessions are crash-free.
- **CHECK:** crash-free sessions cannot be measured today, because the app
  sends no telemetry. The store consoles are the likely source.
- **CHECK:** suggested product measure: how many invited members open the set
  before the next rehearsal. Nothing collects this, and it needs a privacy
  decision first.
