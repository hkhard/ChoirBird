// COND-25: ConductorBird for Mac updates itself, but only after asking.
// The backend checks the clearinghouse; the user picks Update now, Later or
// Skip this version; only "Update now" downloads (from nikielhard.se),
// installs and restarts the app.
import { listen } from '@tauri-apps/api/event'
import { api } from './api'
import { i18n, t } from './i18n.svelte'
import { choose } from './prompts.svelte'

let busy = false

/** Check, ask and maybe install. `say` shows a line in the status area.
 *  `manual`: from ConductorBird > Check for Updates… (also says when there
 *  is nothing new, and when the check failed). */
export async function offerUpdate(manual: boolean, say: (s: string) => void): Promise<void> {
  if (busy) return
  busy = true
  try {
    let offer
    try {
      offer = await api.updateCheck(manual, i18n.lang)
    } catch (e) {
      if (manual) say(t('update.checkFailed', { e: String(e) }))
      return
    }
    if (!offer) {
      if (manual && (await api.updateEnabled().catch(() => false))) {
        say(t('update.latest', { current: await currentVersion() }))
      }
      return
    }
    const notes = offer.notes.trim() ? offer.notes.trim().split('\n').filter((l) => l.trim()) : []
    const pick = await choose(
      t('update.ask', { version: offer.version, current: offer.current }),
      [{ label: t('update.skip') }, { label: t('update.now') }],
      notes,
      t('update.later'),
    )
    if (pick === 0) {
      await api.updateSkip(offer.version).catch(() => {})
      return
    }
    if (pick !== 1) return
    const version = offer.version
    say(t('update.downloading', { version, percent: '' }))
    const stop = await listen<{ downloaded: number; total: number | null }>('update-progress', (ev) => {
      const { downloaded, total } = ev.payload
      if (total && downloaded >= total) say(t('update.installing', { version }))
      else say(t('update.downloading', { version, percent: total ? `${Math.floor((downloaded / total) * 100)} %` : '' }))
    }).catch(() => undefined)
    try {
      // Restarts the app when it worked.
      await api.updateInstall()
    } catch (e) {
      say(t('update.failed', { e: String(e) }))
    } finally {
      stop?.()
    }
  } finally {
    busy = false
  }
}

async function currentVersion(): Promise<string> {
  try {
    const { getVersion } = await import('@tauri-apps/api/app')
    return await getVersion()
  } catch {
    return ''
  }
}
