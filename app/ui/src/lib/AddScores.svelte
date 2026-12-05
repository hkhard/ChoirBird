<script lang="ts">
  // SET-01: add scores to a setlist from inside it. Pick from the library
  // (search, several at once, in the order tapped) or import new files,
  // which are then picked too.
  import type { ScoreEntry } from './api'
  import { t, pickerAccept } from './i18n.svelte'

  interface Props {
    /** The setlist's name (for the heading). */
    name: string
    scores: ScoreEntry[]
    /** Score ids already in the setlist (marked; may be added again). */
    inList: Set<string>
    /** Composer, arranger, tags of a score. */
    subOf: (s: ScoreEntry) => string
    onadd: (ids: string[]) => void
    onclose: () => void
    /** Imports files into the library: the new ids and error messages. */
    onimport: (files: File[]) => Promise<{ added: string[]; failed: string[] }>
  }
  let { name, scores, inList, subOf, onadd, onclose, onimport }: Props = $props()

  let query = $state('')
  let picked: string[] = $state([])
  let busy = $state(false)
  let note = $state('')
  let fileInput: HTMLInputElement | undefined = $state()
  let search: HTMLInputElement | undefined = $state()

  const norm = (s: string) => s.toLocaleLowerCase().normalize('NFD').replace(/\p{M}/gu, '')
  let shown = $derived.by(() => {
    const q = norm(query.trim())
    return q ? scores.filter((s) => norm(`${s.title} ${subOf(s)}`).includes(q)) : scores
  })

  // A keyboard user starts typing at once; on touch the keyboard stays shut.
  $effect(() => {
    if (search && !matchMedia('(pointer: coarse)').matches) search.focus({ preventScroll: true })
  })

  function toggle(id: string) {
    picked = picked.includes(id) ? picked.filter((x) => x !== id) : [...picked, id]
  }

  async function imported(e: Event) {
    const input = e.target as HTMLInputElement
    const files = [...(input.files ?? [])]
    input.value = ''
    if (!files.length) return
    busy = true
    note = ''
    try {
      const r = await onimport(files)
      picked = [...picked, ...r.added.filter((id) => !picked.includes(id))]
      note = [r.added.length ? t('set.addImported', { n: r.added.length }) : '', ...r.failed].filter(Boolean).join(' · ')
    } finally {
      busy = false
    }
  }

  // On the window: a search field in WebKit eats Escape to clear itself.
  function key(e: KeyboardEvent) {
    if (e.key === 'Escape') onclose()
  }
</script>

<svelte:window onkeydown={key} />
<div class="bg" role="presentation" onclick={onclose}></div>
<div class="addsheet glass" role="dialog" aria-modal="true" aria-labelledby="addsc-h" tabindex="-1">
  <h3 id="addsc-h">{t('set.addTitle', { name })}</h3>
  <div class="row">
    <input bind:this={search} class="search" type="search" placeholder={t('lib.search')} bind:value={query} aria-label={t('lib.search')} />
    <button class="chip" onclick={() => fileInput?.click()} disabled={busy}>{busy ? t('lib.importing') : t('set.addImport')}</button>
  </div>
  <ul class="pick" aria-label={t('set.addList')}>
    {#each shown as s (s.file)}
      {@const sub = subOf(s)}
      {@const n = picked.indexOf(s.file)}
      <li>
        <label>
          <input type="checkbox" checked={n >= 0} onchange={() => toggle(s.file)} />
          <span class="t"
            ><span class="title">{s.title}</span>{#if sub}<span class="meta">{sub}</span>{/if}{#if inList.has(s.file)}<span class="meta">{t('set.inList')}</span>{/if}</span
          >
          {#if n >= 0}<span class="order" aria-hidden="true">{n + 1}</span>{/if}
        </label>
      </li>
    {:else}
      <li class="empty">{t('lib.noHits')}</li>
    {/each}
  </ul>
  {#if note}<p class="note" role="status">{note}</p>{/if}
  <div class="actions">
    <button class="chip" onclick={onclose}>{t('common.cancel')}</button>
    <button class="chip on add" disabled={!picked.length} onclick={() => onadd(picked)}
      >{picked.length ? t('set.addN', { n: picked.length }) : t('set.addBtn')}</button
    >
  </div>
  <input
    bind:this={fileInput}
    type="file"
    multiple
    hidden
    accept={pickerAccept('.mxl,.musicxml,.xml,.pdf,.mscz,application/pdf,application/vnd.recordare.musicxml,application/vnd.recordare.musicxml+xml')}
    onchange={imported}
  />
</div>

<style>
  .bg {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.25);
    z-index: 50;
  }
  .addsheet {
    position: fixed;
    z-index: 51;
    left: 50%;
    top: 50%;
    transform: translate(-50%, -50%);
    width: min(32.5rem, 94vw);
    max-height: min(40rem, 86vh);
    padding: 1.125rem 1.25rem;
    border-radius: 1.125rem;
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
    /* Opaque: a list to read and tick, so nothing may show through. */
    background: var(--surface, #fff);
  }
  h3 {
    margin: 0;
    font-size: 1.125rem;
  }
  .row {
    display: flex;
    gap: 0.5rem;
    align-items: center;
  }
  .search {
    flex: 1;
    min-width: 0;
    font-size: 1.0625rem;
    padding: 0.5rem 0.625rem;
    border-radius: 0.625rem;
    border: 1px solid rgba(0, 0, 0, 0.15);
  }
  .pick {
    list-style: none;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    flex: 1;
    min-height: 6rem;
  }
  .pick label {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    min-height: 2.75rem;
    padding: 0.25rem 0.25rem;
    border-bottom: 1px solid rgba(0, 0, 0, 0.08);
    cursor: pointer;
  }
  .pick input {
    width: 1.25rem;
    height: 1.25rem;
    accent-color: var(--accent);
    flex: none;
  }
  .t {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-width: 0;
  }
  .title {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .meta {
    font-size: 0.875rem;
    opacity: 0.75;
  }
  .order {
    flex: none;
    min-width: 1.5rem;
    height: 1.5rem;
    border-radius: 0.75rem;
    background: var(--accent);
    color: var(--accent-ink, #fff);
    font-size: 0.8125rem;
    display: grid;
    place-items: center;
  }
  .empty {
    padding: 0.75rem 0.25rem;
    opacity: 0.75;
  }
  .note {
    margin: 0;
    font-size: 0.9375rem;
  }
  .actions .chip {
    font-size: 1rem;
    padding: 0.5rem 1rem;
  }
  .actions .add:disabled {
    opacity: 0.5;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.5rem;
  }
</style>
