// COND-22: the conductor's tools, reachable from one place. The native
// "Conductor" menu (Mac and Windows) and the conductor row on the page both
// end up here; the page that is showing (the reader or the library) acts on
// the command it can do.
import { untrack } from 'svelte'
import { emit, listen } from '@tauri-apps/api/event'
import { invoke } from '@tauri-apps/api/core'
import { isConductor } from './edition.svelte'
import { api, type Setlist } from './api'
import { t } from './i18n.svelte'
import { choose } from './prompts.svelte'
import { choirError } from './choirError'

export type ConductorAction =
  | 'edit-notes'
  | 'staves'
  | 'instructions'
  | 'rehearsal'
  | 'publish'
  | 'choir'
  | 'settings'
  // COND-23: the choir actions in the Conductor menu.
  | 'members'
  | 'groups'
  | 'code'
  | 'choirs'

/** The last command; `n` counts, so the same command twice is seen twice. */
export const conductorCmd = $state({ action: '' as ConductorAction | '', n: 0 })

export function runConductor(action: ConductorAction) {
  conductorCmd.action = action
  conductorCmd.n++
}

/**
 * Follow commands from mount on: `handle` gets each new one (not one that
 * came before the page was shown). Call inside a component's init.
 */
export function onConductor(handle: (a: ConductorAction) => void) {
  let seen = conductorCmd.n
  $effect(() => {
    const n = conductorCmd.n
    if (n === seen || !conductorCmd.action) return
    seen = n
    const a = conductorCmd.action
    untrack(() => handle(a))
  })
}

let last = ''
let enabledNow: ConductorAction[] = []
/** Grey out the menu items that do not apply where the user is. */
export function conductorMenu(enabled: ConductorAction[]) {
  if (!isConductor()) return
  enabledNow = enabled
  const key = enabled.join(',')
  if (key === last) return
  last = key
  invoke('conductor_menu', { enabled }).catch(() => {})
}

// COND-18: the Conductor menu's shortcuts (lib.rs CONDUCTOR_MENU). On
// Windows the native menu does not see keys typed into the web view, so the
// page answers them itself, for the items the menu has enabled.
const MENU_KEYS: [string, ConductorAction][] = [
  ['ctrl+e', 'edit-notes'],
  ['ctrl+i', 'instructions'],
  ['ctrl+shift+k', 'choir'],
  ['ctrl+shift+m', 'members'],
  ['ctrl+shift+s', 'publish'],
]
let fromKeys = 0

/** What a key press is, as the menu writes it (`ctrl+shift+m`, `f1`). */
export function chord(e: KeyboardEvent): string {
  const k = e.code.startsWith('Key') ? e.code.slice(3).toLowerCase() : e.key.toLowerCase()
  return [e.ctrlKey && 'ctrl', e.altKey && 'alt', e.shiftKey && 'shift', k].filter(Boolean).join('+')
}

/** The menu shortcut `e` stands for, if the menu would take it now. */
export function menuKey(e: KeyboardEvent): ConductorAction | 'help' | null {
  const c = chord(e)
  if (c === 'f1') return 'help'
  const hit = MENU_KEYS.find(([k]) => k === c)
  return hit && enabledNow.includes(hit[1]) ? hit[1] : null
}

function windowsMenuKeys() {
  if (!/Windows/.test(navigator.userAgent)) return
  window.addEventListener(
    'keydown',
    (e) => {
      if (!isConductor() || e.repeat) return
      const a = menuKey(e)
      if (!a) return
      e.preventDefault()
      e.stopPropagation()
      if (a === 'help') {
        emit('open-help').catch(() => {})
        return
      }
      fromKeys = Date.now()
      runConductor(a)
    },
    true,
  )
}

/** Route the native menu's items into `runConductor` (once, at start). */
export function listenConductorMenu() {
  // Should the native menu see the same key too, it does not run twice.
  listen<string>('conductor-action', (e) => {
    if (Date.now() - fromKeys > 500) runConductor(e.payload as ConductorAction)
  }).catch(() => {})
  windowsMenuKeys()
}

/**
 * Send setlist `sl` to a choir (asks which when there are several).
 * Returns what to tell the user; `noChoir` when there is no choir yet.
 */
export async function publishSet(sl: Setlist): Promise<string> {
  try {
    const info = await api.conductorInfo()
    if (!info.choirs.length) return t('set.noChoir')
    let i: number | null = 0
    if (info.choirs.length > 1) i = await choose(t('set.publishTo', { name: sl.name }), info.choirs.map((c) => ({ label: c.name })))
    if (i === null) return ''
    const c = info.choirs[i]
    const r = await api.conductorPublish(sl.id, c.choir_id)
    return t('set.published', { choir: c.name, v: r.version })
  } catch (e) {
    return choirError(e)
  }
}
