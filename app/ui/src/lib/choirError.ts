// COND-14: user-facing text for clearinghouse errors.
import { t } from './i18n.svelte'

/** The ended-plan refusal (402 plan_ended) in the user's language, else the
 *  generic "failed" text with the error. */
export function choirError(e: unknown): string {
  const s = String(e)
  if (s.includes('conductor plan has ended')) return t('cond.planEndedErr')
  return t('choir.failed', { e: s })
}
