// DATA-01 on Android: the library lives inside the app, and Android deletes
// it when the app is uninstalled (or replaced by a build with another
// signature). There is no folder sync on Android yet, so the app reminds
// the user to keep a backup outside the app. Pure logic, tested in the
// harness; the state is kept in localStorage.

const KEY = 'choirbird.backupNudge'
const DAY = 86_400_000
/** Remind again this long after a backup, if new scores came in. */
export const AFTER_BACKUP_DAYS = 30
/** "Later" hides the reminder this long. */
export const SNOOZE_DAYS = 7

export type NudgeState = {
  /** When the last backup was saved outside the app (ms). */
  backedUp?: number
  /** How many of the user's scores the last backup held. */
  scores?: number
  /** Hidden until (ms). */
  snoozed?: number
}

export function load(): NudgeState {
  try {
    return JSON.parse(localStorage.getItem(KEY) ?? '{}') as NudgeState
  } catch {
    return {}
  }
}

function save(s: NudgeState) {
  try {
    localStorage.setItem(KEY, JSON.stringify(s))
  } catch {
    /* private mode: no reminder state, it shows again */
  }
}

/** Show the reminder? `scores`: the user's own scores (not the demo). */
export function shouldNudge(s: NudgeState, scores: number, now: number): boolean {
  if (scores < 1) return false
  if (s.snoozed !== undefined && now < s.snoozed) return false
  if (s.backedUp === undefined) return true
  return scores > (s.scores ?? 0) && now - s.backedUp > AFTER_BACKUP_DAYS * DAY
}

export function backedUp(scores: number, now = Date.now()) {
  save({ ...load(), backedUp: now, scores, snoozed: undefined })
}

export function snooze(now = Date.now()) {
  save({ ...load(), snoozed: now + SNOOZE_DAYS * DAY })
}
