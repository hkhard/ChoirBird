<script lang="ts">
  // COND-01: the conductor's rehearsal notes on a setlist, newest first.
  // ConductorBird adds, edits and removes them; ChoirBird only reads them
  // (and only on sets from a verified conductor, decided by the caller).
  import type { RehearsalNote, Setlist } from './api'
  import Instructions from './Instructions.svelte'
  import { t } from './i18n.svelte'
  import { confirmBox } from './prompts.svelte'

  let {
    setlist,
    editable,
    onsave,
    titleOf = (id: string) => id,
  }: { setlist: Setlist; editable: boolean; onsave: (sl: Setlist) => Promise<void>; titleOf?: (id: string) => string } = $props()

  /** The scores of the set, for the note's "For" picker (COND-01). */
  let pieces = $derived([...new Set(setlist.items.flatMap((it) => (it.kind === 'score' ? [it.score] : [])))])

  const today = () => new Date().toISOString().slice(0, 10)
  let notes = $derived(
    [...(setlist.rehearsal ?? [])].sort((a, b) => (a.date === b.date ? a.title.localeCompare(b.title) : b.date.localeCompare(a.date))),
  )
  let edit: (RehearsalNote & { partsText: string }) | null = $state(null)
  let msg = $state('')

  function start(n?: RehearsalNote) {
    msg = ''
    edit = n
      ? { ...n, partsText: (n.parts ?? []).join(', ') }
      : { id: '', date: today(), title: '', text: '', score: null, parts: [], partsText: '' }
  }

  /** COND-22: start a new note (the Conductor menu and row). */
  export function add() {
    start()
    queueMicrotask(() => document.querySelector<HTMLElement>('.rehearsal input, .rehearsal textarea')?.focus())
  }

  async function save() {
    if (!edit) return
    if (!/^\d{4}-\d{2}-\d{2}$/.test(edit.date)) {
      msg = t('reh.badDate')
      return
    }
    if (!edit.title.trim() && !edit.text.trim()) {
      msg = t('reh.empty')
      return
    }
    const note: RehearsalNote = {
      id: edit.id || `n${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`,
      date: edit.date,
      title: edit.title.trim(),
      text: edit.text.trim(),
      score: edit.score || null,
      parts: edit.partsText
        .split(',')
        .map((p) => p.trim())
        .filter(Boolean),
    }
    const list = (setlist.rehearsal ?? []).filter((n) => n.id !== note.id)
    await onsave({ ...setlist, rehearsal: [...list, note] })
    edit = null
  }

  async function remove(n: RehearsalNote) {
    if (!(await confirmBox(t('reh.removeAsk', { title: n.title || n.date }), t('common.delete')))) return
    await onsave({ ...setlist, rehearsal: (setlist.rehearsal ?? []).filter((x) => x.id !== n.id) })
  }

  function fmt(d: string) {
    const x = new Date(d + 'T12:00:00')
    return isNaN(x.getTime()) ? d : x.toLocaleDateString(undefined, { weekday: 'short', day: 'numeric', month: 'short', year: 'numeric' })
  }
</script>

<section class="rehearsal glass" aria-label={t('reh.title')}>
  <div class="row">
    <h3>{t('reh.title')}</h3>
    {#if editable && !edit}<button class="chip" onclick={() => start()}>{t('reh.add')}</button>{/if}
  </div>
  {#if edit}
    <div class="form">
      <label>{t('reh.date')} <input type="date" bind:value={edit.date} /></label>
      <label>{t('reh.titleLabel')} <input bind:value={edit.title} placeholder={t('reh.titlePh')} /></label>
      <label class="col"
        >{t('reh.text')}
        <textarea bind:value={edit.text} rows="5" placeholder={t('ins.placeholder')}></textarea>
      </label>
      <label
        >{t('reh.score')}
        <select bind:value={edit.score}>
          <option value={null}>{t('reh.wholeSet')}</option>
          {#each pieces as p}<option value={p}>{titleOf(p)}</option>{/each}
        </select>
      </label>
      <label
        >{t('reh.parts')}
        <input bind:value={edit.partsText} placeholder={t('reh.partsPh')} />
      </label>
      <p class="hint">{t('ins.syntax')}</p>
      {#if msg}<p role="alert" class="err">{msg}</p>{/if}
      <div class="row">
        <button class="chip" onclick={() => (edit = null)}>{t('common.cancel')}</button>
        <button class="chip on" onclick={save}>{t('common.save')}</button>
      </div>
    </div>
  {/if}
  {#if notes.length}
    <ol class="notes">
      {#each notes as n (n.id)}
        <li>
          <div class="head">
            <span class="date">{fmt(n.date)}</span>
            {#if n.title}<strong>{n.title}</strong>{/if}
            {#if n.score}<span class="parts">{titleOf(n.score)}</span>{/if}
            {#if n.parts?.length}<span class="parts">{n.parts.join(', ')}</span>{/if}
            {#if editable}
              <span class="acts">
                <button class="chip" onclick={() => start(n)} aria-label={t('reh.editOne', { title: n.title || n.date })}>{t('ins.edit')}</button>
                <button class="chip" onclick={() => remove(n)} aria-label={t('reh.removeOne', { title: n.title || n.date })}
                  >{t('common.delete')}</button
                >
              </span>
            {/if}
          </div>
          {#if n.text}<Instructions text={n.text} />{/if}
        </li>
      {/each}
    </ol>
  {:else if !edit}
    <p class="hint">{editable ? t('reh.noneConductor') : t('reh.none')}</p>
  {/if}
</section>

<style>
  .rehearsal {
    padding: 0.75rem 1rem;
    border-radius: 0.875rem;
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    margin: 0.5rem 0;
  }
  .row {
    display: flex;
    gap: 0.5rem;
    align-items: center;
    flex-wrap: wrap;
  }
  h3 {
    margin: 0;
    font-size: 1rem;
  }
  .form {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }
  .form label {
    display: flex;
    gap: 0.5rem;
    align-items: center;
    flex-wrap: wrap;
  }
  .form .col {
    flex-direction: column;
    align-items: stretch;
  }
  textarea,
  input {
    font: inherit;
  }
  .notes {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 0.625rem;
  }
  .notes li {
    border-left: 0.1875rem solid var(--accent);
    padding-left: 0.625rem;
  }
  .head {
    display: flex;
    gap: 0.5rem;
    align-items: baseline;
    flex-wrap: wrap;
  }
  .date {
    color: var(--ink-muted);
    font-size: 0.875rem;
  }
  .parts {
    font-size: 0.8125rem;
    color: var(--ink-muted);
  }
  .acts {
    margin-left: auto;
    display: flex;
    gap: 0.25rem;
  }
  .hint {
    margin: 0;
    font-size: 0.8125rem;
    color: var(--ink-muted);
  }
  .err {
    margin: 0;
    color: var(--danger, #b3261e);
  }
</style>
