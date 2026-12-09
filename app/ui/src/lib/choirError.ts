// COND-14: user-facing text for clearinghouse errors.
import { t } from './i18n.svelte'
import { folderText } from './folderError'

/** The ended-plan refusal (402 plan_ended) in the user's language, else the
 *  generic "failed" text with the error. */
export function choirError(e: unknown): string {
  const s = String(e)
  if (s.includes('conductor plan has ended')) return t('cond.planEndedErr')
  const f = folderText(s)
  if (f) return f
  return t('choir.failed', { e: s })
}
