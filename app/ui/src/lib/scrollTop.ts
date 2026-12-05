// iOS: a tap on the status bar scrolls the visible pane to the top, like
// every iOS app. The native side (`scrolltop_ios.rs`) sends `cb-scroll-top`;
// the page itself never scrolls, so the pane under the middle of the screen
// (a list, a dialog, a score) and its scrolled ancestors are scrolled here.

import { invoke } from '@tauri-apps/api/core'

function scrollable(el: Element): boolean {
  if (el.scrollTop <= 0) return false
  const y = getComputedStyle(el).overflowY
  return y === 'auto' || y === 'scroll'
}

/** The scrolled panes under the point (x, y), innermost first. */
export function scrolledPanesAt(x: number, y: number): Element[] {
  const out: Element[] = []
  for (let el = document.elementFromPoint(x, y); el; el = el.parentElement) {
    if (scrollable(el)) out.push(el)
  }
  return out
}

export function scrollToTop(): void {
  const reduce = matchMedia('(prefers-reduced-motion: reduce)').matches
  for (const el of scrolledPanesAt(innerWidth / 2, innerHeight / 2)) {
    el.scrollTo({ top: 0, behavior: reduce ? 'auto' : 'smooth' })
  }
}

export function initScrollTop(): void {
  window.addEventListener('cb-scroll-top', scrollToTop)
  // iOS: the native side installs its listener once the page runs.
  void invoke('scroll_top_ready').catch(() => undefined)
}
