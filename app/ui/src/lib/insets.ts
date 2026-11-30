// Safe-area insets as CSS variables --sai-top/right/bottom/left.
//
// app.css defaults them to env(safe-area-inset-*), which is right on iOS and
// on new Android WebViews. Android WebViews before about 140 report env() as
// 0 although the app is drawn edge to edge, so the Android activity
// (MainActivity.kt) passes the real system-bar and cutout insets: read once
// from window.ChoirBirdInsets.get() and pushed on every change through
// window.__choirbirdSetInsets.

export type Insets = { top: number; right: number; bottom: number; left: number }

const SIDES = ['top', 'right', 'bottom', 'left'] as const

export function setInsets(i: Partial<Insets>) {
  const s = document.documentElement.style
  for (const side of SIDES) {
    const v = Number(i[side])
    if (Number.isFinite(v) && v >= 0) s.setProperty(`--sai-${side}`, `${v}px`)
  }
}

export function initInsets() {
  const w = window as unknown as {
    __choirbirdSetInsets?: (i: Partial<Insets>) => void
    ChoirBirdInsets?: { get(): string }
  }
  w.__choirbirdSetInsets = setInsets
  try {
    const raw = w.ChoirBirdInsets?.get()
    if (raw) setInsets(JSON.parse(raw))
  } catch {
    // No bridge (iOS, desktop, harness): env() stays in charge.
  }
}
