// DATA-04: the backend refuses a write that does not fit with the text
// `no-room:<needed MB>:<free MB>` (cantor_library::room); this puts it in
// the user's language.
import { t } from './i18n.svelte'

const NO_ROOM = /no-room:(\d+):(\d+)/g

/** True when `e` is (or contains) a "not enough space" refusal. */
export const isNoRoom = (e: unknown): boolean => /no-room:\d+:\d+/.test(String(e))

/** `e` with every "not enough space" refusal in words. */
export function roomText(e: unknown): string {
  return String(e).replace(NO_ROOM, (_, need, free) => t('data.noRoom', { need, free }))
}
