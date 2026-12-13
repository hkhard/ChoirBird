// COND-02: which app this is. ConductorBird (desktop, the conductor) writes
// instructions and rehearsal notes and publishes sets; ChoirBird (members)
// shows them only on sets from a verified conductor (`setlist.origin`).
import { api } from './api'
import type { Setlist } from './api'

export const edition = $state({ value: 'choir' as 'choir' | 'conductor', loaded: false })

export async function loadEdition() {
  try {
    edition.value = await api.edition()
  } catch {
    edition.value = 'choir'
  }
  edition.loaded = true
}

export function isConductor(): boolean {
  return edition.value === 'conductor'
}

/** May this setlist's instructions and rehearsal notes be shown? */
export function conductorContentVisible(sl: Setlist | null | undefined): boolean {
  return isConductor() || !!sl?.origin
}

/** Product name for this edition. */
export function appName(): string {
  return isConductor() ? 'ConductorBird' : 'ChoirBird'
}

/** The app's mark (its icon) for this edition, as shown in the app. */
export function appMark(): string {
  return isConductor() ? '/conductorbird-mark.svg' : '/choirbird-mark.svg'
}
