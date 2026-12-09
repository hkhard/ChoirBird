<script lang="ts">
  // HELP-02: the first-run introduction. Five steps, each pointing at the
  // control it is about (a spotlight cut out of a dimmed screen) with a
  // short card beside it. Shown once (hint "tour"); Help > "Show the
  // introduction" starts it again. A step whose control is not on screen
  // (another layout, an empty library) shows its card in the middle.
  // Escape or Skip ends it; Back and Next move; focus stays in the card.
  import { t } from './i18n.svelte'
  import type { TourStep } from './helpText'

  let { steps, onclose }: { steps: TourStep[]; onclose: (finished: boolean) => void } = $props()

  let i = $state(0)
  let hole: { x: number; y: number; w: number; h: number } | null = $state(null)
  let card: HTMLDivElement | undefined = $state()
  let cardPos = $state({ x: 0, y: 0, centred: true, over: false })
  let nextBtn: HTMLButtonElement | undefined = $state()
  const step = $derived(steps[i])
  const last = $derived(i === steps.length - 1)

  /** The first visible element marked `data-tour="<target>"`. */
  function target(name: string): HTMLElement | null {
    for (const el of document.querySelectorAll<HTMLElement>(`[data-tour="${name}"]`)) {
      const r = el.getBoundingClientRect()
      if (r.width > 0 && r.height > 0) return el
    }
    return null
  }

  const PAD = 6
  function place() {
    const el = step ? target(step.target) : null
    if (el) {
      el.scrollIntoView({ block: 'nearest', inline: 'nearest' })
      const r = el.getBoundingClientRect()
      // Clipped to the screen, so a tall target cannot push the card off.
      const top = Math.max(r.top - PAD, 0)
      const bottom = Math.min(r.bottom + PAD, window.innerHeight)
      hole = { x: r.left - PAD, y: top, w: r.width + 2 * PAD, h: Math.max(bottom - top, 0) }
    } else {
      hole = null
    }
    // The card: below the spotlight if it fits, else above, else centred.
    queueMicrotask(() => {
      const cw = card?.offsetWidth ?? 320
      const ch = card?.offsetHeight ?? 160
      const vw = window.innerWidth
      const vh = window.innerHeight
      const gap = 12
      if (!hole) {
        cardPos = { x: (vw - cw) / 2, y: (vh - ch) / 2, centred: true, over: false }
        return
      }
      const x = Math.min(Math.max(gap, hole.x + hole.w / 2 - cw / 2), vw - cw - gap)
      let y = hole.y + hole.h + gap
      if (y + ch > vh - gap) y = hole.y - ch - gap
      if (y < gap) {
        // No room beside the spotlight: the card goes at the bottom of the
        // screen.
        cardPos = { x: (vw - cw) / 2, y: vh - ch - gap * 2, centred: true, over: true }
        return
      }
      cardPos = { x, y, centred: false, over: false }
    })
  }

  $effect(() => {
    void i
    place()
    queueMicrotask(() => nextBtn?.focus({ preventScroll: true }))
  })

  function go(d: number) {
    const n = i + d
    if (n < 0) return
    if (n >= steps.length) onclose(true)
    else i = n
  }

  function key(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault()
      onclose(false)
    } else if (e.key === 'ArrowRight') go(1)
    else if (e.key === 'ArrowLeft') go(-1)
    else if (e.key === 'Tab' && card) {
      // Keep focus in the card.
      const f = [...card.querySelectorAll<HTMLElement>('button:not([disabled])')]
      if (!f.length) return
      const at = f.indexOf(document.activeElement as HTMLElement)
      e.preventDefault()
      f[(at + (e.shiftKey ? f.length - 1 : 1)) % f.length].focus()
    }
  }
</script>

<svelte:window onresize={place} />

<div class="tour" role="presentation" onkeydown={key}>
  {#if hole}
    <div
      class="hole"
      aria-hidden="true"
      style="width:{hole.w}px;height:{hole.h}px;transform:translate({hole.x}px,{hole.y}px)"
    ></div>
  {:else}
    <div class="dim" aria-hidden="true"></div>
  {/if}
  <div
    class="card glass"
    class:centred={cardPos.centred}
    class:over={cardPos.over}
    bind:this={card}
    role="dialog"
    aria-modal="true"
    aria-labelledby="tour-title"
    aria-describedby="tour-body"
    style="transform:translate({cardPos.x}px,{cardPos.y}px)"
  >
    <p class="count">{t('tour.step', { n: String(i + 1), total: String(steps.length) })}</p>
    <h2 id="tour-title">{step.title}</h2>
    <p id="tour-body">{step.body}</p>
    <div class="dots" aria-hidden="true">
      {#each steps as _, k (k)}<span class:on={k === i}></span>{/each}
    </div>
    <div class="actions">
      <button class="skip" onclick={() => onclose(false)}>{t('tour.skip')}</button>
      <span class="grow"></span>
      {#if i > 0}<button onclick={() => go(-1)}>{t('tour.back')}</button>{/if}
      <button class="primary" bind:this={nextBtn} onclick={() => go(1)}>{last ? t('tour.done') : t('tour.next')}</button>
    </div>
  </div>
</div>

<style>
  .tour {
    position: fixed;
    inset: 0;
    z-index: 90;
  }
  .dim {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.55);
  }
  /* The spotlight: a clear box whose huge shadow dims everything else. */
  .hole {
    position: fixed;
    left: 0;
    top: 0;
    border-radius: 0.75rem;
    box-shadow:
      0 0 0 0.1875rem var(--accent),
      0 0 0 200vmax rgba(0, 0, 0, 0.55);
    transition: transform 0.25s var(--ease, ease);
    pointer-events: none;
  }
  .card {
    position: fixed;
    left: 0;
    top: 0;
    width: min(22rem, calc(100vw - 1.5rem));
    padding: 1rem 1.125rem;
    border-radius: 1rem;
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    transition: transform 0.25s var(--ease, ease);
    /* Solid, never see-through: the card sits over the dimmed library. */
    background: var(--bg);
    -webkit-backdrop-filter: none;
    backdrop-filter: none;
  }
  .card.over {
    box-shadow: 0 0.5rem 2rem rgba(0, 0, 0, 0.45);
  }
  .count {
    margin: 0;
    font-size: 0.8125rem;
    opacity: 0.8;
  }
  h2 {
    margin: 0;
    font-size: 1.125rem;
  }
  #tour-body {
    margin: 0;
    line-height: 1.45;
  }
  .dots {
    display: flex;
    gap: 0.375rem;
  }
  .dots span {
    width: 0.5rem;
    height: 0.5rem;
    border-radius: 50%;
    background: currentColor;
    opacity: 0.3;
  }
  .dots span.on {
    opacity: 1;
    background: var(--accent);
  }
  .actions {
    display: flex;
    gap: 0.5rem;
    align-items: center;
    margin-top: 0.25rem;
  }
  .grow {
    flex: 1;
  }
  @media (prefers-reduced-motion: reduce) {
    .hole,
    .card {
      transition: none;
    }
  }
</style>
