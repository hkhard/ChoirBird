<script lang="ts">
  // LIB-14: "This system is..." What the staves of one system (line of
  // music) are: from here on, or for this system only. The current guess
  // (the layout of the whole score or an earlier choice) is preselected.
  import { t } from './i18n.svelte'
  import { KINDS, customStart, guess, kindName, presetKinds, presetName, presetsFor, type Kind, type Preset, type Staff } from './staves'

  interface Props {
    /** 0-based system index. */
    index: number
    /** 1-based number of its first bar. */
    bar: number
    staves: Staff[]
    /** What it is now: kind per staff. */
    kinds: string[] | null
    /** The choice made here earlier, if any. */
    chosen: { only: boolean; preset: string } | null
    editable: boolean
    onapply: (only: boolean, preset: Preset, kinds: Kind[]) => Promise<void>
    onreset: () => Promise<void>
    onclose: () => void
  }
  let { index, bar, staves, kinds: now = null, chosen = null, editable, onapply, onreset, onclose }: Props = $props()

  const fits = presetsFor(staves.length)
  const startKinds = (): Kind[] => (now && now.length === staves.length ? (now as Kind[]) : (presetKinds(guess(staves).preset, staves.length) ?? customStart(staves)))
  // The preset whose kinds match what the system is now, else Custom.
  const startPreset = (): Preset => {
    const k = startKinds().join()
    return fits.find((p) => presetKinds(p, staves.length)?.join() === k) ?? 'custom'
  }
  let choice: Preset = $state(startPreset())
  let custom: Kind[] = $state(startKinds())
  let only = $state(chosen?.only ?? false)
  let busy = $state(false)
  let err = $state('')

  function clefName(s: Staff) {
    const c = s.clef === 'G' && s.clef_octave === -1 ? '8' : s.clef
    return ['G', '8', 'F', 'C'].includes(c) ? t(`staves.clef.${c}` as Parameters<typeof t>[0]) : t('staves.clef.other')
  }
  function pick(p: Preset) {
    choice = p
    const k = presetKinds(p, staves.length)
    if (k) custom = k
  }
  async function run(f: () => Promise<void>) {
    busy = true
    err = ''
    try {
      await f()
    } catch (e) {
      err = t('staves.failed', { error: String(e) })
      busy = false
    }
  }
  const apply = () => run(() => onapply(only, choice, choice === 'custom' ? custom : (presetKinds(choice, staves.length) ?? custom)))
  function onkey(e: KeyboardEvent) {
    if (e.key === 'Escape') onclose()
  }
</script>

<svelte:window onkeydown={onkey} />
<div class="sheetbg" role="presentation" onclick={onclose}></div>
<div class="stavesheet systemsheet glass" role="dialog" aria-modal="true" aria-labelledby="system-title">
  <h3 id="system-title">{t('system.title', { n: index + 1 })}</h3>
  <p class="intro">{t('system.intro', { bar })}</p>
  {#if !editable}
    <p class="intro" role="note">{t('system.received')}</p>
  {/if}
  <fieldset class="presets" disabled={!editable}>
    <legend class="sr">{t('system.title', { n: index + 1 })}</legend>
    <div role="radiogroup" aria-labelledby="system-title" class="col">
      {#each fits as p (p)}
        <button class="opt" role="radio" aria-checked={choice === p} class:on={choice === p} onclick={() => pick(p)}>{presetName(p)}</button>
      {/each}
      <button class="opt" role="radio" aria-checked={choice === 'custom'} class:on={choice === 'custom'} onclick={() => (choice = 'custom')}
        >{t('staves.custom')}</button
      >
    </div>
  </fieldset>
  {#if choice === 'custom'}
    <ol class="rows">
      {#each staves as s, i (i)}
        <li>
          <label
            ><span>{t('staves.staff', { n: i + 1 })} <span class="clef">({clefName(s)})</span></span>
            <select bind:value={custom[i]} disabled={!editable}>
              {#each KINDS as k (k)}<option value={k}>{kindName(k)}</option>{/each}
            </select></label
          >
        </li>
      {/each}
    </ol>
  {/if}
  {#if editable}
    <div class="scope" role="radiogroup" aria-label={t('system.scope')}>
      <button class="opt" role="radio" aria-checked={!only} class:on={!only} onclick={() => (only = false)}>{t('system.fromHere')}</button>
      <button class="opt" role="radio" aria-checked={only} class:on={only} onclick={() => (only = true)}>{t('system.only')}</button>
    </div>
  {/if}
  {#if err}<p class="err" role="alert">{err}</p>{/if}
  <div class="actions">
    {#if editable && chosen}
      <button class="reset" onclick={() => run(onreset)} disabled={busy}>{t('system.reset')}</button>
    {/if}
    <button onclick={onclose}>{editable ? t('common.cancel') : t('common.close')}</button>
    {#if editable}
      <button class="primary" onclick={apply} disabled={busy}>{t('staves.apply')}</button>
    {/if}
  </div>
</div>

<style>
  .sheetbg {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.25);
    z-index: 70;
  }
  .stavesheet {
    position: fixed;
    z-index: 71;
    left: 50%;
    top: 50%;
    transform: translate(-50%, -50%);
    width: min(32rem, 92vw);
    max-height: 88vh;
    overflow: auto;
    padding: 1.1rem 1.25rem;
    border-radius: 1.1rem;
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
  }
  h3 {
    margin: 0;
  }
  .intro {
    margin: 0;
    font-size: 0.9rem;
  }
  fieldset {
    border: 0;
    margin: 0;
    padding: 0;
  }
  .sr {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip: rect(0 0 0 0);
  }
  .col,
  .scope {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
  }
  .scope {
    flex-direction: row;
  }
  .scope .opt {
    flex: 1;
  }
  .opt {
    text-align: left;
    min-height: 2.75rem;
    padding: 0.5rem 0.8rem;
    border-radius: 0.6rem;
    border: 1px solid var(--line, rgba(0, 0, 0, 0.15));
    background: transparent;
    color: inherit;
    font-size: 1rem;
  }
  .opt.on {
    background: var(--accent);
    color: var(--accent-ink);
    border-color: var(--accent);
  }
  .rows {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 0.45rem;
  }
  .rows label {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.6rem;
    font-size: 0.95rem;
  }
  .clef {
    opacity: 0.75;
  }
  select {
    font-size: 1rem;
    min-height: 2.75rem;
    padding: 0.3rem 0.5rem;
  }
  .err {
    margin: 0;
    color: var(--danger, #b00020);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    flex-wrap: wrap;
    gap: 0.6rem;
    margin-top: 0.3rem;
  }
  .actions .reset {
    margin-right: auto;
  }
  .actions button {
    min-height: 2.75rem;
    padding: 0 1rem;
  }
</style>
