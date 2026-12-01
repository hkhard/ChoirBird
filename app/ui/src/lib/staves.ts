// LIB-13: what the staves of a recognised score are. The note reader sees
// staves and clefs, not instruments; these are the defaults offered, the
// guess from the clefs, and the roles sent to `set_staff_layout`.
import { t } from './i18n.svelte'

export interface Staff {
  clef: string
  clef_octave: number
}
export interface StaffRole {
  name: string
  program: number | null
  octave_down: boolean
  kind: string
}

/** What one staff can be. `program` is General MIDI, 0-based; null = sung. */
export const KINDS = ['song', 'soprano', 'alto', 'tenor', 'bass', 'women', 'men', 'piano', 'guitar', 'organ', 'instrument'] as const
export type Kind = (typeof KINDS)[number]
const PROGRAM: Record<Kind, number | null> = {
  song: null, soprano: null, alto: null, tenor: null, bass: null, women: null, men: null,
  piano: 0, guitar: 24, organ: 19, instrument: 73,
}

export const PRESETS = ['song_piano', 'song_guitar', 'piano', 'satb', 'choir2', 'satb_piano', 'song'] as const
export type Preset = (typeof PRESETS)[number] | 'custom'
const PRESET_KINDS: Record<(typeof PRESETS)[number], Kind[]> = {
  song_piano: ['song', 'piano', 'piano'],
  song_guitar: ['song', 'guitar'],
  piano: ['piano', 'piano'],
  satb: ['soprano', 'alto', 'tenor', 'bass'],
  choir2: ['women', 'men'],
  satb_piano: ['soprano', 'alto', 'tenor', 'bass', 'piano', 'piano'],
  song: ['song'],
}

/** The presets that fit this many staves. */
export function presetsFor(n: number): (typeof PRESETS)[number][] {
  return PRESETS.filter((p) => PRESET_KINDS[p].length === n)
}

export function presetKinds(p: Preset, n: number): Kind[] | null {
  if (p === 'custom') return null
  const k = PRESET_KINDS[p]
  return k.length === n ? [...k] : null
}

/** Clefs top to bottom as one string: "G", "F", "C", "8" for a treble clef
 * with an 8 under it (a tenor). */
function clefs(staves: Staff[]): string {
  return staves.map((s) => (s.clef === 'G' && s.clef_octave === -1 ? '8' : s.clef[0] ?? '?')).join('')
}

/**
 * The best default for these staves, and whether it is sure enough to use
 * without asking. Two treble staves (song + guitar? two pianists?) or one
 * treble over one bass (piano? a hymn in two staves?) are asked.
 */
export function guess(staves: Staff[]): { preset: Preset; sure: boolean } {
  const c = clefs(staves)
  switch (c) {
    case 'G':
      return { preset: 'song', sure: true }
    case 'GGF':
      return { preset: 'song_piano', sure: true }
    case 'GG8F':
    case 'GGGF':
      return { preset: 'satb', sure: true }
    case 'GG8FGF':
    case 'GGGFGF':
      return { preset: 'satb_piano', sure: true }
    case 'GG':
      return { preset: 'song_guitar', sure: false }
    case 'GF':
      return { preset: 'piano', sure: false }
    case 'GGFF':
      return { preset: 'satb', sure: false }
    default:
      return { preset: 'custom', sure: false }
  }
}

/** A sensible kind per staff for "Custom": voices by clef. */
export function customStart(staves: Staff[]): Kind[] {
  return staves.map((s) => (s.clef === 'F' ? 'bass' : s.clef === 'G' && s.clef_octave === -1 ? 'tenor' : 'song'))
}

export function kindName(k: Kind): string {
  return t(`staves.kind.${k}` as Parameters<typeof t>[0])
}

export function presetName(p: Preset): string {
  return t(`staves.preset.${p}` as Parameters<typeof t>[0])
}

/**
 * Roles for the backend, one per staff. Neighbouring staves of the same
 * kind become one part (the two piano staves), except voices, which stay
 * one part per staff (numbered when repeated: "Song 1", "Song 2").
 * A tenor on a treble clef and a guitar sound an octave lower.
 */
export function roles(staves: Staff[], kinds: Kind[]): StaffRole[] {
  const vocal = (k: Kind) => PROGRAM[k] === null
  const total: Record<string, number> = {}
  kinds.forEach((k) => (total[k] = (total[k] ?? 0) + 1))
  const seen: Record<string, number> = {}
  return kinds.map((k, i) => {
    let name = kindName(k)
    if (vocal(k) && total[k] > 1) {
      seen[k] = (seen[k] ?? 0) + 1
      name = `${name} ${seen[k]}`
    }
    const treble = staves[i]?.clef === 'G'
    return {
      name,
      program: PROGRAM[k],
      octave_down: k === 'guitar' || (k === 'tenor' && treble) || (k === 'men' && treble),
      kind: k,
    }
  })
}

// LIB-14: arrangement per system. A staff can change player from one line
// of music to the next (a piano intro, then the choir).
export interface SystemInfo {
  first_measure: number
  measures: number
  clefs: Staff[]
}
export interface SystemChoice {
  system: number
  only: boolean
  preset: string
  roles: StaffRole[]
}
export interface StaffLayout {
  staves: Staff[]
  roles: StaffRole[] | null
  preset: string | null
  systems?: SystemInfo[]
  choices?: SystemChoice[]
  per_system?: StaffRole[][]
  editable?: boolean
}

/** The system a measure (0-based) is on. */
export function systemOf(systems: SystemInfo[], measure: number): number {
  let k = 0
  systems.forEach((s, i) => {
    if (s.first_measure <= Math.max(0, measure)) k = i
  })
  return k
}

/** What a system is, in words ("Piano" or "Women, Men"). */
export function describe(roles: StaffRole[]): string {
  return [...new Set(roles.map((r) => r.name))].join(', ')
}

/** Systems whose arrangement differs from the one before (system 0 too). */
export function changesAt(per: StaffRole[][]): boolean[] {
  return per.map((r, i) => i === 0 || describe(r) !== describe(per[i - 1]))
}

/** Replace the choice of one system (scope `only` or from here on);
 * `null` roles reset that system to automatic. */
export function withChoice(choices: SystemChoice[], system: number, only: boolean, preset: string, roles: StaffRole[] | null): SystemChoice[] {
  const rest = choices.filter((c) => c.system !== system)
  return roles ? [...rest, { system, only, preset, roles }].sort((a, b) => a.system - b.system) : rest
}
