// HELP-01: which help applies here: the platform and the edition.
import type { Ctx, Platform } from './helpText'
import { isConductor } from './edition.svelte'

export function platform(): Platform {
  const ua = typeof navigator === 'undefined' ? '' : navigator.userAgent
  if (/Android/.test(ua)) return 'android'
  // iPadOS reports itself as a Mac with touch.
  if (/iPad|iPhone/.test(ua) || (/Macintosh/.test(ua) && navigator.maxTouchPoints > 1)) return 'ios'
  if (/Windows/.test(ua)) return 'windows'
  return 'mac'
}

export function helpCtx(): Ctx {
  return { platform: platform(), conductor: isConductor() }
}
