<script lang="ts">
  // PLAY-09: choose what one part plays as. Opened from the instrument name
  // on the part's row in the mixer. The sound changes at once; when nothing
  // is playing, the part's first note is given so it can be compared by ear.
  import { onMount } from 'svelte'
  import { api, type ChannelInfo } from './api'
  import { t, type Key } from './i18n.svelte'

  interface Props {
    file: string
    index: number
    channel: ChannelInfo
    playing: boolean
    onclose: () => void
  }
  let { file, index, channel = $bindable(), playing, onclose }: Props = $props()

  /** GM programs that are easy to sing along with. */
  const GOOD = [52, 53, 0, 19, 73, 71, 48, 42]

  let dlg: HTMLDialogElement | undefined = $state()
  let gm: [number, string][] = $state([])
  const families = $derived(Array.from({ length: 16 }, (_, i) => t(`gm.family${i}` as Key)))
  const name = (p: number) => gm[p]?.[1] ?? ''
  const fallback = $derived(channel.default_program ?? channel.program)

  onMount(() => {
    // A real modal: focus stays inside, Escape closes, and focus goes back
    // to the instrument button.
    dlg?.showModal()
    api.instruments().then((g) => (gm = g))
  })

  async function choose(program: number | null) {
    const now = (await api.setInstrument(file, index, program)) ?? program ?? fallback
    channel = { ...channel, program: now, instrument: name(now) || channel.instrument }
    if (!playing) api.pitchPipe(index).catch(() => {})
  }
</script>

{#snippet option(p: number)}
  <button class="opt" class:on={channel.program === p} aria-pressed={channel.program === p} onclick={() => choose(p)}>
    <span>{name(p)}</span>
    {#if channel.program === p}<span aria-hidden="true">✓</span>{/if}
  </button>
{/snippet}

<!-- svelte-ignore a11y_no_noninteractive_element_interactions, a11y_click_events_have_key_events -->
<dialog
  bind:this={dlg}
  class="instpicker"
  aria-labelledby="inst-title"
  onclose={onclose}
  onclick={(e) => e.target === dlg && dlg?.close()}
  onkeydown={(e) => e.stopPropagation()}
>
  <div class="body">
    <header>
      <div>
        <h3 id="inst-title">{t('vs.instrumentFor', { label: channel.label })}</h3>
        <p class="now" role="status">{t('inst.now', { name: channel.instrument })}</p>
      </div>
      <button class="primary done" onclick={() => dlg?.close()}>{t('common.done')}</button>
    </header>
    <div class="list">
      {#if gm.length}
        <button class="reset" disabled={channel.program === fallback} onclick={() => choose(null)}>{t('inst.reset', { name: name(fallback) })}</button>
        <h4>{t('inst.good')}</h4>
        <div class="group">
          {#each GOOD as p (p)}{@render option(p)}{/each}
        </div>
        <h4>{t('inst.all')}</h4>
        {#each families as fam, f (f)}
          <details>
            <summary>{fam}</summary>
            <div class="group">
              {#each gm.slice(f * 8, f * 8 + 8) as [p] (p)}{@render option(p)}{/each}
            </div>
          </details>
        {/each}
      {/if}
    </div>
  </div>
</dialog>

<style>
  .instpicker {
    width: min(26rem, 94vw);
    max-height: min(40rem, 84vh);
    padding: 0;
    border: 1px solid var(--line);
    border-radius: 1.1rem;
    background: var(--surface);
    color: var(--text);
    overflow: hidden;
  }
  .instpicker::backdrop {
    background: rgba(0, 0, 0, 0.25);
  }
  .body {
    display: flex;
    flex-direction: column;
    max-height: min(40rem, 84vh);
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.75rem;
    padding: 1rem 1.1rem 0.75rem;
    border-bottom: 1px solid var(--line);
  }
  h3 {
    margin: 0;
    font-size: 1.0625rem;
  }
  h4 {
    margin: 0.9rem 0 0.35rem;
    font-size: 0.875rem;
  }
  .now {
    margin: 0.15rem 0 0;
    font-size: 0.875rem;
    color: var(--ink-muted);
  }
  .done {
    min-height: 2.75rem;
    flex: none;
  }
  .list {
    overflow-y: auto;
    overscroll-behavior: contain;
    padding: 0.75rem 1.1rem 1.1rem;
  }
  .group {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
  }
  .opt,
  .reset {
    width: 100%;
    min-height: 2.75rem;
    justify-content: space-between;
    text-align: left;
  }
  .opt.on {
    background: var(--accent-soft);
    border-color: var(--accent);
    font-weight: 600;
  }
  details {
    border-bottom: 1px solid var(--line);
  }
  details[open] {
    padding-bottom: 0.6rem;
  }
  summary {
    min-height: 2.75rem;
    line-height: 2.75rem;
    cursor: pointer;
  }
</style>
