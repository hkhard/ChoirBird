// VIEW-10: zoom that shows a chosen number of systems, remembered for each
// page of each score on this device. Pure functions: no DOM, no storage
// access except the two small load/save helpers at the end.
import type { MeasureBox } from './pdf'

/** What the user chose for a page: a number of systems to show, or a plain
 *  zoom factor (1 = the page as the page view fits it). */
export type PageZoom = { systems: 1 | 2 | 3 } | { zoom: number }
/** Per page (1-based), for one score. */
export type PageZooms = Record<number, PageZoom>

/** A system on a page, in fractions of the page (as the measure boxes). */
export interface SystemBox {
  x: number
  y: number
  w: number
  h: number
}

/** The systems of page `page`, top to bottom: the page's measure boxes
 *  grouped by their vertical overlap. Empty when the page has no boxes. */
export function systemsOnPage(boxes: MeasureBox[] | null, page: number): SystemBox[] {
  const on = (boxes ?? []).filter((b) => b.page === page && b.w > 0 && b.h > 0).sort((a, b) => a.y - b.y)
  const out: { x0: number; x1: number; y0: number; y1: number }[] = []
  for (const b of on) {
    const last = out[out.length - 1]
    // Same system: the box starts above the middle of the system so far.
    if (last && b.y < (last.y0 + last.y1) / 2) {
      last.x0 = Math.min(last.x0, b.x)
      last.x1 = Math.max(last.x1, b.x + b.w)
      last.y1 = Math.max(last.y1, b.y + b.h)
    } else out.push({ x0: b.x, x1: b.x + b.w, y0: b.y, y1: b.y + b.h })
  }
  return out.map((s) => ({ x: s.x0, y: s.y0, w: s.x1 - s.x0, h: s.y1 - s.y0 }))
}

/** The part of the page that group `g` of `n` systems covers. A page's
 *  last group may hold fewer systems. */
export function groupRect(systems: SystemBox[], n: number, g: number): SystemBox | null {
  const part = systems.slice(g * n, g * n + n)
  if (!part.length) return null
  const x0 = Math.min(...part.map((s) => s.x))
  const x1 = Math.max(...part.map((s) => s.x + s.w))
  const y0 = part[0].y
  const y1 = Math.max(...part.map((s) => s.y + s.h))
  return { x: x0, y: y0, w: x1 - x0, h: y1 - y0 }
}

export function groupCount(systems: SystemBox[], n: number): number {
  return Math.ceil(systems.length / n)
}

/** The group that holds system `i`. */
export function groupOf(i: number, n: number): number {
  return Math.floor(Math.max(0, i) / n)
}

/** Index of the system a measure box belongs to, -1 when none. */
export function systemOf(systems: SystemBox[], box: { y: number; h: number }): number {
  const mid = box.y + box.h / 2
  let best = -1
  let dist = Infinity
  systems.forEach((s, i) => {
    const d = mid < s.y ? s.y - mid : mid > s.y + s.h ? mid - (s.y + s.h) : 0
    if (d < dist) {
      dist = d
      best = i
    }
  })
  return best
}

export const FOCUS_MIN = 0.5
export const FOCUS_MAX = 4
/** Air around a group, as a share of the pane. */
const AIR = 0.04

/** The zoom at which every group of `n` systems on the page fits the pane,
 *  and the biggest one fills it. `pageW` x `pageH` is the page at zoom 1,
 *  `paneW` x `paneH` the pane, all in CSS pixels. Null without systems. */
export function focusZoom(systems: SystemBox[], n: number, pageW: number, pageH: number, paneW: number, paneH: number): number | null {
  if (!systems.length || pageW <= 0 || pageH <= 0 || paneW <= 0 || paneH <= 0) return null
  let tall = 0
  let wide = 0
  for (let g = 0; g < groupCount(systems, n); g++) {
    const r = groupRect(systems, n, g)!
    tall = Math.max(tall, r.h)
    wide = Math.max(wide, r.w)
  }
  if (tall <= 0 || wide <= 0) return null
  const z = Math.min((paneH * (1 - 2 * AIR)) / (tall * pageH), (paneW * (1 - 2 * AIR)) / (wide * pageW))
  return Math.round(Math.min(FOCUS_MAX, Math.max(FOCUS_MIN, z)) * 100) / 100
}

/** Where to scroll so group rectangle `r` sits in the middle of the pane.
 *  `pageW` x `pageH` is the page as drawn now; `left`, `top` its corner in
 *  the scrolled content. */
export function groupScroll(r: SystemBox, pageW: number, pageH: number, left: number, top: number, paneW: number, paneH: number): { left: number; top: number } {
  return {
    left: Math.max(0, left + (r.x + r.w / 2) * pageW - paneW / 2),
    top: Math.max(0, top + (r.y + r.h / 2) * pageH - paneH / 2),
  }
}

/** What applies on `page`: its own choice, or else the nearest earlier
 *  page's (a choice holds from its page on, until another page has one). */
export function zoomFor(zooms: PageZooms, page: number): PageZoom | null {
  for (let p = page; p >= 1; p--) if (zooms[p]) return zooms[p]
  return null
}

const KEY = 'choirbird.pageZoom.'

function valid(v: unknown): PageZoom | null {
  if (!v || typeof v !== 'object') return null
  const o = v as Record<string, unknown>
  if (o.systems === 1 || o.systems === 2 || o.systems === 3) return { systems: o.systems }
  if (typeof o.zoom === 'number' && Number.isFinite(o.zoom)) return { zoom: Math.min(FOCUS_MAX, Math.max(FOCUS_MIN, o.zoom)) }
  return null
}

/** Read what was stored for a score; anything unreadable is left out. */
export function parseZooms(text: string | null): PageZooms {
  const out: PageZooms = {}
  if (!text) return out
  try {
    const raw = JSON.parse(text) as Record<string, unknown>
    for (const [k, v] of Object.entries(raw ?? {})) {
      const p = Number(k)
      const z = valid(v)
      if (Number.isInteger(p) && p >= 1 && z) out[p] = z
    }
  } catch {
    /* A broken entry is the same as none. */
  }
  return out
}

/** The zooms of score `id` on this device. */
export function loadZooms(id: string): PageZooms {
  try {
    return parseZooms(localStorage.getItem(KEY + id))
  } catch {
    return {}
  }
}

export function saveZooms(id: string, zooms: PageZooms) {
  try {
    if (Object.keys(zooms).length) localStorage.setItem(KEY + id, JSON.stringify(zooms))
    else localStorage.removeItem(KEY + id)
  } catch {
    /* Storage full or off: the zoom then lasts for this session only. */
  }
}
