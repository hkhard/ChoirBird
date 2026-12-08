// COND-22: what the note editor needs to know about the MusicXML, and what
// a key press asks the backend to do. The UI reads the document; all edits
// happen in Rust (`correct_note`), so the file stays as the backend writes it.
import type { EditAction } from './keymaps'

export interface Addr {
  part: number
  measure: number
  note: number
}

export interface NoteInfo {
  rest: boolean
  step: string
  alter: number
  octave: number
  type: string
  dots: number
  tied: boolean
  /** A chord member other than the first note. */
  chord: boolean
  grace: boolean
  /** The measure's number attribute ("12"). */
  number: string
  /** The part's name ("Alto"). */
  partName: string
  /** Key signature in force (fifths). */
  fifths: number
  /** Clef sign in force on the note's staff ("G", "F", "C"). */
  clef: string
  /** Verse 1's lyric text and syllabic ("single", "begin", ...), '' when none. */
  lyric: string
  syllabic: string
}

const STEPS = ['C', 'D', 'E', 'F', 'G', 'A', 'B']
const PC = [0, 2, 4, 5, 7, 9, 11]

let cache: { xml: string; doc: Document } | null = null
function docOf(xml: string): Document {
  if (cache?.xml === xml) return cache.doc
  const doc = new DOMParser().parseFromString(xml, 'application/xml')
  cache = { xml, doc }
  return doc
}

const parts = (doc: Document) => [...doc.querySelectorAll('score-partwise > part')]
const measures = (part: Element) => [...part.querySelectorAll(':scope > measure')]
const notes = (m: Element) => [...m.querySelectorAll(':scope > note')]
const txt = (el: Element | null | undefined, sel: string) => el?.querySelector(sel)?.textContent?.trim() ?? ''

/** What the note at `a` is. Null when there is no such note. */
export function noteInfo(xml: string, a: Addr): NoteInfo | null {
  const doc = docOf(xml)
  const part = parts(doc)[a.part]
  if (!part) return null
  const ms = measures(part)
  const m = ms[a.measure]
  const n = m && notes(m)[a.note]
  if (!n) return null
  const staff = txt(n, ':scope > staff') || '1'
  let fifths = 0
  let clef = 'G'
  // The last key and clef before (or in) this measure, in document order.
  for (const mm of ms.slice(0, a.measure + 1)) {
    for (const at of mm.querySelectorAll(':scope > attributes')) {
      const f = txt(at, 'key > fifths')
      if (f) fifths = Number(f)
      for (const c of at.querySelectorAll('clef')) {
        if ((c.getAttribute('number') ?? '1') === staff) clef = txt(c, 'sign') || clef
      }
    }
  }
  const id = part.getAttribute('id')
  const partName = txt(doc.querySelector(`part-list > score-part[id="${id}"]`), 'part-name') || `${a.part + 1}`
  return {
    rest: !!n.querySelector(':scope > rest'),
    step: txt(n, 'pitch > step') || 'C',
    alter: Number(txt(n, 'pitch > alter') || 0),
    octave: Number(txt(n, 'pitch > octave') || 4),
    type: txt(n, ':scope > type') || 'quarter',
    dots: n.querySelectorAll(':scope > dot').length,
    tied: !!n.querySelector(':scope > tie[type="start"]'),
    chord: !!n.querySelector(':scope > chord'),
    grace: !!n.querySelector(':scope > grace'),
    number: m.getAttribute('number') ?? `${a.measure + 1}`,
    partName,
    fifths,
    clef,
    lyric: txt(lyricOf(n, 1), 'text'),
    syllabic: txt(lyricOf(n, 1), 'syllabic'),
  }
}

const lyricOf = (n: Element, verse: number) =>
  [...n.querySelectorAll(':scope > lyric')].find((l) => (l.getAttribute('number') ?? '1') === String(verse)) ?? null

/** The index of the last note of `a`'s chord (a itself when it has no chord). */
export function chordEnd(xml: string, a: Addr): number {
  const m = measures(parts(docOf(xml))[a.part] ?? docOf(xml).documentElement)[a.measure]
  const ns = m ? notes(m) : []
  let k = a.note
  while (ns[k + 1]?.querySelector(':scope > chord')) k++
  return k
}

/** What to select after a phase 3 edit: the new note after an insert or a
 * chord addition, the note now in the removed one's place after a delete. */
export function afterEdit(edit: string, a: Addr, before: string): (xml: string) => Addr | null {
  if (edit.startsWith('ins:') || edit.startsWith('chord:')) {
    const at = { ...a, note: chordEnd(before, a) + 1 }
    return () => at
  }
  if (edit === 'del') {
    return (xml) => {
      const m = measures(parts(docOf(xml))[a.part] ?? docOf(xml).documentElement)[a.measure]
      const n = m ? notes(m).length : 0
      if (a.note < n) return a
      if (n > 0) return { ...a, note: n - 1 }
      return null
    }
  }
  return () => a
}

/** The lowest pitch with letter `l` above the note (a note added to its chord). */
export function above(i: NoteInfo, l: string): { step: string; alter: number; octave: number } {
  const from = i.octave * 7 + STEPS.indexOf(i.step)
  let o = i.octave
  while (o * 7 + STEPS.indexOf(l) <= from) o++
  return { step: l, alter: keyAlter(l, i.fifths), octave: o }
}

/** The accidental the key signature gives a step (fifths > 0 sharps). */
export function keyAlter(step: string, fifths: number): number {
  const sharps = ['F', 'C', 'G', 'D', 'A', 'E', 'B']
  if (fifths > 0 && sharps.slice(0, fifths).includes(step)) return 1
  if (fifths < 0 && [...sharps].reverse().slice(0, -fifths).includes(step)) return -1
  return 0
}

const midi = (step: string, alter: number, octave: number) => (octave + 1) * 12 + PC[STEPS.indexOf(step)] + alter

/** The spelling of a semitone up (sharps) or down (flats) from a note. */
export function semitone(i: NoteInfo, up: boolean): { step: string; alter: number; octave: number } {
  const target = midi(i.step, i.alter, i.octave) + (up ? 1 : -1)
  const si = STEPS.indexOf(i.step)
  const ni = (si + (up ? 1 : 6)) % 7
  const noct = i.octave + (up && si === 6 ? 1 : !up && si === 0 ? -1 : 0)
  const nalter = target - midi(STEPS[ni], 0, noct)
  // The next letter when it needs no accidental (E -> F, F# -> G) ...
  if (nalter === 0) return { step: STEPS[ni], alter: 0, octave: noct }
  // ... else the same letter raised or lowered (F -> F#), within one.
  const same = i.alter + (up ? 1 : -1)
  if (Math.abs(same) <= 1) return { step: i.step, alter: same, octave: i.octave }
  return { step: STEPS[ni], alter: nalter, octave: noct }
}

/** The pitch with letter `l` nearest to the note (for a rest: in the middle of the staff). */
export function nearest(i: NoteInfo, l: string): { step: string; alter: number; octave: number } {
  const alter = keyAlter(l, i.fifths)
  if (i.rest) return { step: l, alter, octave: i.clef === 'F' ? 3 : 4 }
  const from = i.octave * 7 + STEPS.indexOf(i.step)
  let best = { step: l, alter, octave: i.octave }
  let bestD = 99
  for (const o of [i.octave - 1, i.octave, i.octave + 1]) {
    const d = Math.abs(o * 7 + STEPS.indexOf(l) - from)
    if (d < bestD) {
      bestD = d
      best = { step: l, alter, octave: o }
    }
  }
  return best
}

/** The backend edit string for an editing action on note `i` (null: not an edit or not possible). */
export function editFor(action: EditAction, i: NoteInfo): string | null {
  const set = (p: { step: string; alter: number; octave: number }) => `set:${p.step}:${p.alter}:${p.octave}`
  const pitch = (p: { step: string; alter: number; octave: number }) => `${p.step}:${p.alter}:${p.octave}`
  if (action.startsWith('letter:')) return set(nearest(i, action.slice(7)))
  // Phase 3. A new note gets the selected note's value.
  if (action.startsWith('insert:')) return `ins:${pitch(nearest(i, action.slice(7)))}:${i.type}:${i.dots}`
  if (action === 'insert') return i.rest ? `ins:rest:${i.type}:${i.dots}` : `ins:${pitch(i)}:${i.type}:${i.dots}`
  if (action === 'delete') return 'del'
  if (action.startsWith('chord:')) return i.rest ? null : `chord:${pitch(above(i, action.slice(6)))}`
  if (action === 'chord-third') return i.rest ? null : `chord:${pitch(above(i, STEPS[(STEPS.indexOf(i.step) + 2) % 7]))}`
  if (action.startsWith('dur:')) return `dur:${action.slice(4)}:0`
  if (action === 'rest') return i.rest ? null : 'rest'
  if (action === 'dot') return `dur:${i.type}:${(i.dots + 1) % 3}`
  if (i.rest) return null
  switch (action) {
    case 'step-up':
      return 'step:1'
    case 'step-down':
      return 'step:-1'
    case 'oct-up':
      return 'step:7'
    case 'oct-down':
      return 'step:-7'
    case 'semi-up':
      return set(semitone(i, true))
    case 'semi-down':
      return set(semitone(i, false))
    case 'sharp':
      return 'acc:1'
    case 'flat':
      return 'acc:-1'
    case 'natural':
      return 'acc:0'
    case 'tie':
      return `tie:${i.tied ? 0 : 1}`
  }
  return null
}

/** Where a moving action goes from `a` (chord members and grace notes are skipped). */
export function move(xml: string, a: Addr, action: EditAction): Addr | null {
  const doc = docOf(xml)
  const ps = parts(doc)
  const heads = (p: number): Addr[] => {
    const out: Addr[] = []
    const part = ps[p]
    if (!part) return out
    measures(part).forEach((m, mi) =>
      notes(m).forEach((n, ni) => {
        if (!n.querySelector(':scope > chord') && !n.querySelector(':scope > grace')) out.push({ part: p, measure: mi, note: ni })
      }),
    )
    return out
  }
  const all = heads(a.part)
  // The head of a's chord: the last head at or before it.
  let at = -1
  all.forEach((h, k) => {
    if (h.measure < a.measure || (h.measure === a.measure && h.note <= a.note)) at = k
  })
  if (action === 'next') return all[at + 1] ?? null
  if (action === 'prev') return at > 0 ? all[at - 1] : null
  if (action === 'bar-next') return all.find((h) => h.measure > a.measure) ?? null
  if (action === 'bar-prev') return all.find((h) => h.measure === a.measure - 1) ?? (a.measure > 0 ? all.findLast((h) => h.measure < a.measure) ?? null : null)
  if (action === 'part-up' || action === 'part-down') {
    const p = a.part + (action === 'part-up' ? -1 : 1)
    const other = heads(p)
    return other.find((h) => h.measure === a.measure) ?? other.find((h) => h.measure > a.measure) ?? null
  }
  return null
}

/** The first note of written measure `measure` in part `part`. */
export function firstOf(xml: string, part: number, measure: number): Addr | null {
  const m = measures(parts(docOf(xml))[part] ?? docOf(xml).documentElement)[measure]
  if (!m) return null
  const k = notes(m).findIndex((n) => !n.querySelector(':scope > chord'))
  return k < 0 ? null : { part, measure, note: k }
}

const TYPE_SV: Record<string, string> = {
  whole: 'helnot',
  half: 'halvnot',
  quarter: 'fjärdedel',
  eighth: 'åttondel',
  '16th': 'sextondel',
  '32nd': 'trettiotvåendel',
  '64th': 'sextiofjärdedel',
}

/** "D♯5 quarter" / "rest, half" for the status line. */
export function describeNote(i: NoteInfo, lang: 'sv' | 'en'): string {
  const value = (lang === 'sv' ? (TYPE_SV[i.type] ?? i.type) : i.type) + '.'.repeat(i.dots)
  if (i.rest) return `${lang === 'sv' ? 'paus' : 'rest'}, ${value}`
  const acc = ['𝄫', '♭', '', '♯', '𝄪'][i.alter + 2] ?? ''
  return `${i.step}${acc}${i.octave} ${value}${i.tied ? (lang === 'sv' ? ', bunden' : ', tied') : ''}`
}
