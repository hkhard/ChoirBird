// COND-22: the note editor's keys. A keymap turns a key press into an
// editor action. Four presets, close to the programs conductors know; the
// conductor picks one in Settings > General ("Note editing keys").

export type EditAction =
  | 'next'
  | 'prev'
  | 'bar-next'
  | 'bar-prev'
  | 'part-up'
  | 'part-down'
  | 'step-up'
  | 'step-down'
  | 'semi-up'
  | 'semi-down'
  | 'oct-up'
  | 'oct-down'
  | 'rest'
  | 'dot'
  | 'tie'
  | 'sharp'
  | 'flat'
  | 'natural'
  | 'undo'
  | 'redo'
  | 'play'
  | 'help'
  | 'done'
  // Phase 3: insert after, add to the chord, remove, lyrics, time signature.
  | 'insert'
  | 'chord-third'
  | 'delete'
  | 'lyric'
  | 'time'
  | `letter:${Letter}`
  | `chord:${Letter}`
  | `insert:${Letter}`
  | `dur:${Duration}`

export type Letter = 'A' | 'B' | 'C' | 'D' | 'E' | 'F' | 'G'
export type Duration = 'whole' | 'half' | 'quarter' | 'eighth' | '16th' | '32nd' | '64th'
export type KeymapId = 'musescore' | 'sibelius' | 'dorico' | 'finale'

/** A key chord: modifiers in this order, then the key ("Mod" = Cmd on a Mac, Ctrl elsewhere). */
type Chord = string

const common: Record<Chord, EditAction> = {
  ArrowRight: 'next',
  ArrowLeft: 'prev',
  'Mod+ArrowRight': 'bar-next',
  'Mod+ArrowLeft': 'bar-prev',
  'Mod+z': 'undo',
  'Mod+Shift+z': 'redo',
  'Mod+y': 'redo',
  Escape: 'done',
  '?': 'help',
  'Shift+?': 'help',
  ' ': 'play',
  a: 'letter:A',
  b: 'letter:B',
  c: 'letter:C',
  d: 'letter:D',
  e: 'letter:E',
  f: 'letter:F',
  g: 'letter:G',
  // Shift+letter adds that note above to the chord (MuseScore, Sibelius);
  // Mod+Shift+letter inserts a note after the selection.
  ...Object.fromEntries(['a', 'b', 'c', 'd', 'e', 'f', 'g'].flatMap((l) => [
    [`Shift+${l}`, `chord:${l.toUpperCase()}` as EditAction],
    [`Mod+Shift+${l}`, `insert:${l.toUpperCase()}` as EditAction],
  ])),
  // Removing a note (the bar gets shorter); plain Delete makes a rest.
  'Mod+Backspace': 'delete',
  'Mod+Delete': 'delete',
  'Mod+l': 'lyric',
}

// The digit row: value per key, as the program does it.
const digits = (m: Record<string, Duration>) => Object.fromEntries(Object.entries(m).map(([k, v]) => [k, `dur:${v}` as EditAction]))

export const KEYMAPS: Record<KeymapId, Record<Chord, EditAction>> = {
  // MuseScore 4: arrows move a semitone, Alt+Shift a step, Mod an octave;
  // 1..7 = 64th..whole; 0 rest; T tie; Alt+arrows another part.
  musescore: {
    ...common,
    ArrowUp: 'semi-up',
    ArrowDown: 'semi-down',
    'Alt+Shift+ArrowUp': 'step-up',
    'Alt+Shift+ArrowDown': 'step-down',
    'Mod+ArrowUp': 'oct-up',
    'Mod+ArrowDown': 'oct-down',
    'Alt+ArrowUp': 'part-up',
    'Alt+ArrowDown': 'part-down',
    ...digits({ 1: '64th', 2: '32nd', 3: '16th', 4: 'eighth', 5: 'quarter', 6: 'half', 7: 'whole' }),
    '.': 'dot',
    0: 'rest',
    t: 'tie',
    'Shift+=': 'tie',
    '+': 'tie',
    'Shift++': 'tie',
    '#': 'sharp',
    'Shift+#': 'sharp',
    '-': 'flat',
    '=': 'natural',
    Delete: 'rest',
    Backspace: 'rest',
  },
  // Sibelius: the keypad layout on the digit row (1..7 = 64th..whole),
  // arrows a semitone, Mod an octave, Enter ties, 0 rest.
  sibelius: {
    ...common,
    ArrowUp: 'semi-up',
    ArrowDown: 'semi-down',
    'Shift+ArrowUp': 'step-up',
    'Shift+ArrowDown': 'step-down',
    'Mod+ArrowUp': 'oct-up',
    'Mod+ArrowDown': 'oct-down',
    'Alt+ArrowUp': 'part-up',
    'Alt+ArrowDown': 'part-down',
    ...digits({ 1: '64th', 2: '32nd', 3: '16th', 4: 'eighth', 5: 'quarter', 6: 'half', 7: 'whole' }),
    '.': 'dot',
    0: 'rest',
    Enter: 'tie',
    t: 'time',
    // Sibelius's keypad accidentals (7, 8, 9) collide with the values on
    // the digit row, so these follow MuseScore.
    '#': 'sharp',
    'Shift+#': 'sharp',
    '-': 'flat',
    '=': 'natural',
    Delete: 'rest',
    Backspace: 'rest',
  },
  // Dorico: 2..8 = 64th..whole (6 = quarter), Alt+arrows a step,
  // Shift+Alt a semitone, Mod+Alt an octave, plain arrows another part;
  // comma rest, T tie, = sharp, - flat, 0 natural.
  dorico: {
    ...common,
    'Alt+ArrowUp': 'step-up',
    'Alt+ArrowDown': 'step-down',
    'Shift+Alt+ArrowUp': 'semi-up',
    'Shift+Alt+ArrowDown': 'semi-down',
    'Mod+Alt+ArrowUp': 'oct-up',
    'Mod+Alt+ArrowDown': 'oct-down',
    ArrowUp: 'part-up',
    ArrowDown: 'part-down',
    ...digits({ 2: '64th', 3: '32nd', 4: '16th', 5: 'eighth', 6: 'quarter', 7: 'half', 8: 'whole' }),
    '.': 'dot',
    ',': 'rest',
    t: 'tie',
    'Shift+l': 'lyric',
    'Shift+m': 'time',
    '=': 'sharp',
    '-': 'flat',
    0: 'natural',
    Delete: 'rest',
    Backspace: 'rest',
  },
  // Finale Speedy Entry: arrows a step, Shift+arrows an octave, + and -
  // a semitone; 1..7 = 64th..whole; Backspace rest; = tie.
  finale: {
    ...common,
    ArrowUp: 'step-up',
    ArrowDown: 'step-down',
    'Shift+ArrowUp': 'oct-up',
    'Shift+ArrowDown': 'oct-down',
    'Mod+ArrowUp': 'part-up',
    'Mod+ArrowDown': 'part-down',
    '+': 'semi-up',
    'Shift++': 'semi-up',
    'Shift+=': 'semi-up',
    '-': 'semi-down',
    ...digits({ 1: '64th', 2: '32nd', 3: '16th', 4: 'eighth', 5: 'quarter', 6: 'half', 7: 'whole' }),
    '.': 'dot',
    '=': 'tie',
    '*': 'natural',
    'Shift+*': 'natural',
    Backspace: 'rest',
    Delete: 'rest',
  },
}

const mac = typeof navigator !== 'undefined' && /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent)

/** The chord a key press makes, e.g. "Mod+Shift+z". */
export function chordOf(e: KeyboardEvent): Chord {
  const mod = mac ? e.metaKey : e.ctrlKey
  const key = e.key.length === 1 ? e.key.toLowerCase() : e.key
  return [mod && 'Mod', e.altKey && 'Alt', e.shiftKey && 'Shift', key].filter(Boolean).join('+')
}

/** The action of a key press in keymap `id`, if any. */
export function actionOf(id: KeymapId, e: KeyboardEvent): EditAction | null {
  const map = KEYMAPS[id] ?? KEYMAPS.musescore
  const c = chordOf(e)
  if (map[c]) return map[c]
  // Alt changes the character on a Mac keyboard: try the physical key.
  if (e.altKey && /^Key[A-Z]$|^Digit\d$/.test(e.code)) {
    const k = e.code.slice(-1).toLowerCase()
    const alt = [mac ? e.metaKey && 'Mod' : e.ctrlKey && 'Mod', 'Alt', e.shiftKey && 'Shift', k].filter(Boolean).join('+')
    if (map[alt]) return map[alt]
  }
  return null
}

/** Shown keys for a chord ("Mod+Shift+z" -> "⇧⌘Z" on a Mac, "Ctrl+Shift+Z" elsewhere). */
export function showChord(c: Chord): string {
  const names: Record<string, string> = {
    ArrowUp: '↑',
    ArrowDown: '↓',
    ArrowLeft: '←',
    ArrowRight: '→',
    ' ': 'Space',
    Escape: 'Esc',
    Backspace: '⌫',
    Delete: 'Del',
    Enter: '↵',
  }
  const parts = c === '+' ? ['+'] : c.split(/\+(?!$)/)
  const key = parts.pop() ?? ''
  const k = names[key] ?? key.toUpperCase()
  if (mac) {
    const m = { Mod: '⌘', Alt: '⌥', Shift: '⇧' } as Record<string, string>
    return parts.map((p) => m[p]).join('') + k
  }
  return [...parts.map((p) => (p === 'Mod' ? 'Ctrl' : p)), k].join('+')
}

/** The keys of each action in a keymap, for the cheat sheet. */
export function keysOf(id: KeymapId): [EditAction, string[]][] {
  const out = new Map<EditAction, string[]>()
  for (const [c, a] of Object.entries(KEYMAPS[id])) {
    if (c === 'Shift+?') continue
    out.set(a, [...(out.get(a) ?? []), showChord(c)])
  }
  return [...out]
}
