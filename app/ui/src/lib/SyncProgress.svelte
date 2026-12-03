<script lang="ts">
  // COND-20: what peer-to-peer fetching is doing right now, so a slow
  // download never looks frozen. Fed by `p2p-progress` events.
  import { onMount } from 'svelte'
  import { listen } from '@tauri-apps/api/event'
  import { t } from './i18n.svelte'

  type P = { set_id: string; name: string; state: string; bytes: number; size: number; device: number; devices: number }
  let sets: Record<string, P> = $state({})
  const mb = (b: number) => (b / 1e6).toFixed(b < 1e7 ? 1 : 0)
  const line = (p: P) =>
    p.state === 'connecting'
      ? t('p2p.connecting', { name: p.name, n: p.device || 1, total: p.devices || 1 })
      : p.state === 'receiving'
        ? t('p2p.receiving', { name: p.name, got: mb(p.bytes), size: mb(p.size) })
        : p.state === 'done'
          ? t('p2p.done', { name: p.name })
          : p.state === 'waking'
            ? t('p2p.waking', { name: p.name })
            : t('p2p.waiting', { name: p.name })

  onMount(() => {
    const timers: Record<string, number> = {}
    const un = listen<P>('p2p-progress', (ev) => {
      const p = ev.payload
      sets[p.set_id] = p
      clearTimeout(timers[p.set_id])
      // Finished lines go away after a while; waiting ones stay until retried.
      if (p.state === 'done') timers[p.set_id] = setTimeout(() => delete sets[p.set_id], 6000) as unknown as number
    }).catch(() => undefined)
    return () => un.then((f) => f?.())
  })
</script>

{#if Object.keys(sets).length}
  <div class="p2p" role="status" aria-live="polite">
    {#each Object.values(sets) as p (p.set_id)}
      <div class="row">
        <span>{line(p)}</span>
        {#if p.state === 'receiving' && p.size > 0}
          <progress max={p.size} value={p.bytes} aria-label={p.name}></progress>
        {/if}
      </div>
    {/each}
  </div>
{/if}

<style>
  .p2p {
    display: grid;
    gap: 0.25rem;
    padding: 0.5rem 0.75rem;
    font-size: 0.875rem;
  }
  .row {
    display: flex;
    gap: 0.5rem;
    align-items: center;
    flex-wrap: wrap;
  }
  progress {
    flex: 1 1 8rem;
    min-width: 6rem;
    height: 0.5rem;
    accent-color: var(--accent);
  }
</style>
