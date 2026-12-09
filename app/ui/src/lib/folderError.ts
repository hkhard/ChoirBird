// COND-19: the backend refuses a library folder that overlaps a choir's
// shared folder (and the other way round) with a code; this words it.
import { t } from './i18n.svelte'

/** The refusal in the user's language, or null when `e` is another error. */
export function folderText(e: unknown): string | null {
  const s = String(e)
  if (s.includes('folder-overlap:library')) return t('cfg.folderOverlapLibrary')
  const m = s.match(/folder-overlap:choir:(.*)$/)
  return m ? t('cfg.folderOverlapChoir', { choir: m[1].trim() }) : null
}
