<script lang="ts">
  // COND-22: the conductor's tools as one visible row of named buttons,
  // where they apply (the setlist page, the reader). The same actions are
  // in the Conductor menu of the menu bar.
  import { t } from './i18n.svelte'
  import { runConductor, type ConductorAction } from './conductor.svelte'

  interface Item {
    action: ConductorAction
    label: string
    /** The main action here (filled coral). */
    primary?: boolean
    /** On/off state (e.g. editing notes). */
    pressed?: boolean
    disabled?: boolean
    /** Shortcut shown in the tooltip, e.g. "⌘E". */
    keys?: string
  }
  let { items, status = '' }: { items: Item[]; status?: string } = $props()
</script>

<div class="condrow" role="toolbar" aria-label={t('cond.row')}>
  <span class="tag" aria-hidden="true">{t('cond.rowTag')}</span>
  {#each items as it (it.action)}
    <button
      class="chip"
      class:on={it.primary || it.pressed}
      data-action={it.action}
      aria-pressed={it.pressed === undefined ? undefined : it.pressed}
      disabled={it.disabled}
      title={it.keys ? `${it.label} (${it.keys})` : it.label}
      onclick={() => runConductor(it.action)}>{it.label}</button
    >
  {/each}
  {#if status}<span class="status" role="status">{status}</span>{/if}
</div>

<style>
  .condrow {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
    padding: 0.5rem 0.75rem;
    margin: 0.5rem 0;
    border-radius: var(--radius-m, 0.75rem);
    border: 1px solid var(--glass-border);
    border-left: 0.25rem solid var(--accent);
    background: var(--surface);
    animation: cond-in 180ms ease-out;
  }
  .tag {
    font-size: 0.75rem;
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--accent);
    margin-right: 0.25rem;
  }
  .chip {
    font-size: 0.875rem;
  }
  .status {
    font-size: 0.8125rem;
    color: var(--ink-muted);
  }
  @keyframes cond-in {
    from {
      transform: translateY(-0.375rem);
      opacity: 0;
    }
    to {
      transform: none;
      opacity: 1;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .condrow {
      animation: none;
    }
  }
</style>
