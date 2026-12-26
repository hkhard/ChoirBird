# Design

Draft, 2026-12-26. Lines marked **CHECK** are guesses for the product owner
to confirm. Reader layouts are in `docs/design/reader-layouts.md`.

## Character

**CHECK:** calm, warm and musical. The score is the main thing on screen, and
controls stay out of its way.

## How it looks

- **Themes:** light, dark and sepia. All colours come from skin tokens.
- **Accent:** ChoirBird coral, `#B83E26` light, `#A8381F` sepia, `#FF7A5C`
  dark. Text on it uses `--accent-ink`.
- **Surfaces:** translucent "liquid glass" bars and panels. Menus that float
  over the score use a stronger fill so their text stays readable.
- **Shape and type:** rounded controls, pill-shaped switches, sizes in rem.
- **Marks:** a bird for ChoirBird, a C and bird for ConductorBird. Each app
  shows only its own name and mark.

## How it behaves

- The original PDF is shown first. Engraved notation is an option beside it.
- The cursor follows the audio, and the page turns by itself.
- **Practice** mode has the rehearsal controls. **Performance** mode shows
  the music and locks editing.
- On a phone, no control covers the music.
- ConductorBird's tools live in the menu bar. The conductor row keeps the
  score and setlist tools in view.
- Questions use the app's own dialogs, never `window.prompt` or `confirm`.
- Words match the device: "tap" on a tablet, "click" on a computer, and no
  Apple terms on Android or Windows.
- Errors say in plain language what happened and what to do, in Swedish or
  English.

## Limits we hold

| What | Limit | Checked by |
|---|---|---|
| Accessibility findings | 0 | `run.sh a11y` |
| Contrast on score pages | 7:1 or better | `run.sh skins` |
| Motion | transforms only, 60 fps target, honours reduced motion | `run.sh harness` |
| Swedish and English | every string in both | `node tools/i18n_check.mjs` |

## Open

- The iPhone library header and landscape layout are due for a redesign, from
  a mock-up agreed with the product owner first (`docs/ROADMAP.md`).
- **CHECK:** the columns layout on iPad may need tuning after real use.
