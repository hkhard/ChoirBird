<script lang="ts">
  // LIB-13: "What are these staves?" One of the defaults that fit the number
  // of staves, or Custom: a choice per staff.
  import { t } from './i18n.svelte'
  import { KINDS, customStart, guess, kindName, presetKinds, presetName, presetsFor, type Kind, type Preset, type Staff } from './staves'

  interface Props {
    staves: Staff[]
    /** The earlier choice, if any. */
    preset?: string | null
    kinds?: string[] | null
    onapply: (preset: Preset, kinds: Kind[]) => Promise<void>
    onclose: () => void
    /** LIB-14: the systems, what each is, and whether it changes there. */
    systems?: { bar: number; what: string; changes: boolean; chosen: boolean }[]
    onsystem?: (index: number) => void
    onresetall?: () => Promise<void>
  }
  let { staves, preset: was = null, kinds: wasKinds = null, onapply, onclose, systems = [], onsystem, onresetall }: Props = $props()

  const fits = presetsFor(staves.length)
  const start = (): Preset => {
    if (was && (was === 'custom' || (fits as string[]).includes(was))) return was as Preset
    return guess(staves).preset
  }
  let choice: Preset = $state(start())
  let custom: Kind[] = $state(
    wasKinds && wasKinds.length === staves.length ? (wasKinds as Kind[]) : (presetKinds(start(), staves.length) ?? customStart(staves)),
  )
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
  async function apply() {
    busy = true
    err = ''
    try {
      await onapply(choice, choice === 'custom' ? custom : (presetKinds(choice, staves.length) ?? custom))
    } catch (e) {
      err = t('staves.failed', { error: String(e) })
      busy = false
    }
  }
</script>

<div class="sheetbg" role="presentation" onclick={onclose}></div>
<div class="stavesheet glass" role="dialog" aria-modal="true" aria-labelledby="staves-title">
  <h3 id="staves-title">{t('staves.title')}</h3>
  <p class="intro">{t('staves.intro', { n: staves.length })}</p>
  <div class="presets" role="radiogroup" aria-labelledby="staves-title">
    {#each fits as p (p)}
      <button class="opt" role="radio" aria-checked={choice === p} class:on={choice === p} onclick={() => pick(p)}>{presetName(p)}</button>
    {/each}
    <button class="opt" role="radio" aria-checked={choice === 'custom'} class:on={choice === 'custom'} onclick={() => (choice = 'custom')}
      >{t('staves.custom')}</button
    >
  </div>
  {#if choice === 'custom'}
    <ol class="rows">
      {#each staves as s, i (i)}
        <li>
          <label
            ><span>{t('staves.staff', { n: i + 1 })} <span class="clef">({clefName(s)})</span></span>
            <select bind:value={custom[i]}>
              {#each KINDS as k (k)}<option value={k}>{kindName(k)}</option>{/each}
            </select></label
          >
        </li>
      {/each}
    </ol>
  {/if}
  {#if systems.length > 1}
    <h4 id="systems-title">{t('system.list')}</h4>
    <ol class="systems" aria-labelledby="systems-title">
      {#each systems as s, i (i)}
        <li>
          <button class="sys" class:changes={s.changes} onclick={() => onsystem?.(i)}
            ><span class="mark" aria-hidden="true">{s.changes ? '▸' : ''}</span>{t('system.row', { n: i + 1, bar: s.bar, what: s.what })}{#if s.changes && i > 0}<span
                class="tag">{t('system.changes')}</span
              >{/if}{#if s.chosen}<span class="tag">{t('system.chosen')}</span>{/if}</button
          >
        </li>
      {/each}
    </ol>
    {#if onresetall && systems.some((s) => s.chosen)}
      <button class="resetall" onclick={() => onresetall?.()}>{t('system.resetAll')}</button>
    {/if}
  {/if}
  {#if err}<p class="err" role="alert">{err}</p>{/if}
  <div class="actions">
    <button onclick={onclose}>{t('common.cancel')}</button>
    <button class="primary" onclick={apply} disabled={busy}>{t('staves.apply')}</button>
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
  .presets {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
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
  h4 {
    margin: 0.3rem 0 0;
    font-size: 0.95rem;
  }
  .systems {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
  }
  .sys,
  .resetall {
    width: 100%;
    text-align: left;
    min-height: 2.75rem;
    padding: 0.4rem 0.6rem;
    border-radius: 0.5rem;
    border: 1px solid var(--line, rgba(0, 0, 0, 0.15));
    background: transparent;
    color: inherit;
    font-size: 0.95rem;
  }
  .sys.changes {
    border-color: var(--accent);
  }
  .mark {
    display: inline-block;
    width: 1rem;
    color: var(--accent);
  }
  .tag {
    margin-left: 0.5rem;
    font-size: 0.8rem;
    padding: 0.05rem 0.4rem;
    border-radius: 0.4rem;
    background: var(--accent);
    color: var(--accent-ink);
  }
  .err {
    margin: 0;
    color: var(--danger, #b00020);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.6rem;
    margin-top: 0.3rem;
  }
  .actions button {
    min-height: 2.75rem;
    padding: 0 1rem;
  }
</style>
