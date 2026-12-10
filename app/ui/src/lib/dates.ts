// COND-23: the member register's date checks, the same rules as
// `cantor_choir::dates` (the backend checks again on save). Dates are read as
// people write them and stored one way: `YYYY-MM-DD`, or a year alone.

export type Ymd = [number, number, number]
export type DateProblem = 'unreadable' | 'future' | 'too_old' | 'before_birth'

const leap = (y: number) => (y % 4 === 0 && y % 100 !== 0) || y % 400 === 0
const daysIn = (y: number, m: number) => [31, leap(y) ? 29 : 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][m - 1] ?? 0
const real = (y: number, m: number, d: number): Ymd | null => (y >= 1000 && y <= 9999 && m >= 1 && m <= 12 && d >= 1 && d <= daysIn(y, m) ? [y, m, d] : null)
const cmp = (a: Ymd, b: Ymd) => a[0] - b[0] || a[1] - b[1] || a[2] - b[2]
const fmt = ([y, m, d]: Ymd) => `${String(y).padStart(4, '0')}-${String(m).padStart(2, '0')}-${String(d).padStart(2, '0')}`
const yearOnly = (s: string) => (/^\d{4}$/.test(s.trim()) ? Number(s.trim()) : null)

/** 1980-05-17, 1980/5/17, 19800517, 17.5.1980, 17/5/1980, 17-5-1980. */
export function parseDate(s: string): Ymd | null {
  s = s.trim()
  if (/^\d{8}$/.test(s)) return real(+s.slice(0, 4), +s.slice(4, 6), +s.slice(6, 8))
  const p = s.split(/[-/.]/).map((x) => x.trim())
  if (p.length !== 3 || p.some((x) => !/^\d+$/.test(x))) return null
  if (p[0].length === 4) return real(+p[0], +p[1], +p[2])
  if (p[2].length === 4 && p[0].length <= 2 && p[1].length <= 2) return real(+p[2], +p[1], +p[0])
  return null
}

export function todayYmd(d = new Date()): Ymd {
  return [d.getFullYear(), d.getMonth() + 1, d.getDate()]
}

type Checked = { value: string } | { problem: DateProblem }

export function checkBirthday(s: string, today = todayYmd()): Checked {
  s = s.trim()
  if (!s) return { value: '' }
  const y = yearOnly(s)
  const date = y !== null ? ([y, 1, 1] as Ymd) : parseDate(s)
  if (!date) return { problem: 'unreadable' }
  if (cmp(date, today) > 0) return { problem: 'future' }
  if (date[0] < today[0] - 120) return { problem: 'too_old' }
  return { value: y !== null ? String(y) : fmt(date) }
}

export function checkSince(s: string, birthday: string, today = todayYmd()): Checked {
  s = s.trim()
  if (!s) return { value: '' }
  const sy = yearOnly(s)
  const date = sy !== null ? ([sy, 1, 1] as Ymd) : parseDate(s)
  if (!date) return { problem: 'unreadable' }
  if (cmp(date, today) > 0) return { problem: 'future' }
  if (date[0] < 1850) return { problem: 'too_old' }
  const by = yearOnly(birthday)
  const born = by !== null ? ([by, 1, 1] as Ymd) : parseDate(birthday)
  if (born && (sy !== null || by !== null ? date[0] < born[0] : cmp(date, born) < 0)) return { problem: 'before_birth' }
  return { value: sy !== null ? String(sy) : fmt(date) }
}
