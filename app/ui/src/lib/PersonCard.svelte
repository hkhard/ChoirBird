<script lang="ts">
  // COND-23: one person of the member register in a card of its own, over
  // the register. Several can be open at once; each is moved by its title
  // bar (or its move handle and the arrow keys) and comes to the front when
  // touched. Moving uses transforms only and reads the layout once, when a
  // drag starts (AGENTS.md: no layout reads during drags).
  import { untrack } from 'svelte'
  import type { Group, Person } from './api'
  import { t } from './i18n.svelte'
  import { invoke } from '@tauri-apps/api/core'
  import { checkBirthday, checkSince, type DateProblem } from './dates'

  let {
    person,
    groups,
    choirs,
    z,
    offset,
    appDevice,
    onsave,
    ondelete,
    onclose,
    onfront,
    onmissingname,
    windowed = false,
  }: {
    person: Person
    groups: Group[]
    choirs: { choir_id: string; name: string }[]
    z: number
    /** Where the card starts, in rem from the default place (cascade). */
    offset: number
    /** The device name when this person has ChoirBird, '' if not, null when unknown. */
    appDevice: (p: Person) => string | null
    onsave: (p: Person) => void
    ondelete: (p: Person) => void
    onclose: () => void
    onfront: () => void
    onmissingname: () => void
    /** In a window of its own: fills it, and the window is what moves. */
    windowed?: boolean
  } = $props()

  const PARTS = ['S1', 'S2', 'A1', 'A2', 'T1', 'T2', 'B1', 'B2']
  const NOT_IN = '\u0001'
  const uid = Math.random().toString(36).slice(2, 8)

  /** The card's own copy; saved or dropped as a whole. */
  let edit: Person = $state(untrack(() => ({ ...person, groups: person.groups.map((m) => ({ ...m })) })))
  let nameEl: HTMLInputElement | undefined = $state()
  let cardEl: HTMLElement | undefined = $state()
  /** Moved by this much (px) from where the card starts. */
  let dx = $state(0)
  let dy = $state(0)
  let dragging = $state(false)

  $effect(() => {
    untrack(() => nameEl?.focus())
  })

  const formGroups = $derived(groups.filter((g) => g.choir === edit.choir))
  function roleOf(id: string) {
    const m = edit.groups.find((x) => x.group === id)
    return m ? m.role : NOT_IN
  }
  function setRole(id: string, role: string) {
    const rest = edit.groups.filter((x) => x.group !== id)
    edit.groups = role === NOT_IN ? rest : [...rest, { group: id, role }]
  }

  // COND-23: dates must be possible (on the calendar, not ahead, not
  // before birth). Checked when leaving the field and on Save; a good date
  // is rewritten one way (17.5.1980 -> 1980-05-17).
  let bdayProblem: DateProblem | null = $state(null)
  let sinceProblem: DateProblem | null = $state(null)
  let bdayEl: HTMLInputElement | undefined = $state()
  let sinceEl: HTMLInputElement | undefined = $state()
  function checkDates(rewrite: boolean) {
    const b = checkBirthday(edit.birthday)
    bdayProblem = 'problem' in b ? b.problem : null
    if (rewrite && 'value' in b) edit.birthday = b.value
    const s = checkSince(edit.since, 'value' in b ? b.value : '')
    sinceProblem = 'problem' in s ? s.problem : null
    if (rewrite && 'value' in s) edit.since = s.value
    return !bdayProblem && !sinceProblem
  }
  const dateText = (p: DateProblem, field: 'birthday' | 'since') => t(`reg.date.${p}`, { field: t(field === 'birthday' ? 'reg.birthday' : 'reg.since') })

  function submit(e: Event) {
    e.preventDefault()
    if (!edit.name.trim()) {
      onmissingname()
      nameEl?.focus()
      return
    }
    if (!checkDates(true)) {
      ;(bdayProblem ? bdayEl : sinceEl)?.focus()
      return
    }
    onsave($state.snapshot(edit) as Person)
  }

  // ---- moving
  let start = { x: 0, y: 0, dx: 0, dy: 0, minX: 0, maxX: 0, minY: 0, maxY: 0 }
  /** The one layout read: how far the card may go. The card is on top of
   * everything and free of the register; only the window bounds it, and at
   * least its title bar stays in the window. */
  function bounds() {
    const r = cardEl?.getBoundingClientRect()
    if (!r) return { minX: -1e9, maxX: 1e9, minY: -1e9, maxY: 1e9 }
    return {
      minX: dx - r.left - r.width + 96,
      maxX: dx + (window.innerWidth - r.right) + r.width - 96,
      minY: dy - r.top,
      maxY: dy + (window.innerHeight - r.top) - 56,
    }
  }
  const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v))
  function down(e: PointerEvent) {
    onfront()
    if (e.button !== 0 || (e.target as HTMLElement).closest('button:not(.grip), input, select, textarea')) return
    e.preventDefault()
    start = { x: e.clientX, y: e.clientY, dx, dy, ...bounds() }
    dragging = true
    ;(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId)
  }
  function move(e: PointerEvent) {
    if (!dragging) return
    dx = clamp(start.dx + e.clientX - start.x, start.minX, start.maxX)
    dy = clamp(start.dy + e.clientY - start.y, start.minY, start.maxY)
  }
  function up() {
    dragging = false
  }
  /** The keyboard way to move: arrows on the handle (Shift: further). */
  function arrows(e: KeyboardEvent) {
    const step = e.shiftKey ? 64 : 16
    const d = { ArrowLeft: [-step, 0], ArrowRight: [step, 0], ArrowUp: [0, -step], ArrowDown: [0, step] }[e.key]
    if (!d) return
    e.preventDefault()
    const b = bounds()
    dx = clamp(dx + d[0], b.minX, b.maxX)
    dy = clamp(dy + d[1], b.minY, b.maxY)
  }

  const title = $derived(person.id ? person.name : t('reg.new'))
  const device = $derived(person.id ? appDevice(edit) : null)
</script>

<section
  bind:this={cardEl}
  class="pcard glass"
  class:dragging
  class:windowed
  role={windowed ? undefined : 'dialog'}
  aria-labelledby="pc-title-{uid}"
  style="z-index: {z}; --off: {offset}rem; transform: translate({dx}px, {dy}px)"
  onpointerdowncapture={onfront}
  onfocusin={onfront}
>
  <div class="titlebar" role="presentation" onpointerdown={windowed ? undefined : down} onpointermove={move} onpointerup={up} onpointercancel={up}>
    {#if !windowed}<button type="button" class="grip" aria-label={t('reg.moveCard', { name: title })} title={t('reg.moveCardHint')} onkeydown={arrows}>⠿</button>{/if}
    <h3 id="pc-title-{uid}">{title}</h3>
    {#if !windowed}<button type="button" class="x" onclick={onclose} aria-label={t('reg.closeCard', { name: title })}>×</button>{/if}
  </div>
  <form class="form" onsubmit={submit} aria-label={person.id ? t('reg.edit', { name: person.name }) : t('reg.new')}>
    <div class="cols">
      <div class="col1">
        <label class="col">{t('reg.name')} <input bind:this={nameEl} bind:value={edit.name} autocomplete="off" aria-required="true" /></label>
        <div class="two">
          <label class="col"
            >{t('reg.part')}
            <input bind:value={edit.part} list="pc-parts-{uid}" placeholder="S1" aria-describedby="pc-parthint-{uid}" />
          </label>
          <label class="col"
            >{t('reg.statusLabel')}
            <select bind:value={edit.status}>
              <option value="active">{t('reg.active')}</option>
              <option value="leave">{t('reg.leave')}</option>
              <option value="former">{t('reg.former')}</option>
            </select>
          </label>
        </div>
        <p class="hint" id="pc-parthint-{uid}">{t('reg.partHint')}</p>
        <datalist id="pc-parts-{uid}">{#each PARTS as p (p)}<option value={p}></option>{/each}</datalist>
        {#if choirs.length}
          <label class="col"
            >{t('reg.choir')}
            <select bind:value={edit.choir}>
              {#each choirs as c (c.choir_id)}<option value={c.choir_id}>{c.name}</option>{/each}
              <option value="">{t('reg.noChoir')}</option>
            </select>
          </label>
        {/if}
        <div class="two">
          <label class="col">{t('reg.phone')} <input type="tel" bind:value={edit.phone} autocomplete="off" /></label>
          <label class="col">{t('reg.email')} <input type="email" bind:value={edit.email} autocomplete="off" /></label>
        </div>
        <label class="col">{t('reg.street')} <input bind:value={edit.street} autocomplete="off" /></label>
        <div class="two">
          <label class="col narrow">{t('reg.postcode')} <input bind:value={edit.postcode} autocomplete="off" /></label>
          <label class="col">{t('reg.city')} <input bind:value={edit.city} autocomplete="off" /></label>
        </div>
      </div>
      <div class="col2">
        {#if formGroups.length}
          <fieldset class="grps">
            <legend>{t('reg.groupsRoles')}</legend>
            {#each formGroups as g (g.id)}
              <label class="grow"
                ><span>{g.name}</span>
                <select value={roleOf(g.id)} onchange={(e) => setRole(g.id, e.currentTarget.value)}>
                  <option value={NOT_IN}>{t('reg.notInGroup')}</option>
                  <option value="">{t('reg.plainMember')}</option>
                  {#each g.roles as r (r)}<option value={r}>{r}</option>{/each}
                </select>
              </label>
            {/each}
          </fieldset>
        {/if}
        <div class="two">
          <label class="col"
            >{t('reg.birthday')}
            <input
              bind:this={bdayEl}
              bind:value={edit.birthday}
              placeholder="1980-05-17"
              autocomplete="off"
              aria-invalid={bdayProblem ? 'true' : undefined}
              aria-describedby={bdayProblem ? `pc-bday-${uid}` : `pc-datehint-${uid}`}
              onblur={() => checkDates(true)}
            /></label
          >
          <label class="col"
            >{t('reg.since')}
            <input
              bind:this={sinceEl}
              bind:value={edit.since}
              placeholder="2019"
              autocomplete="off"
              aria-invalid={sinceProblem ? 'true' : undefined}
              aria-describedby={sinceProblem ? `pc-since-${uid}` : `pc-datehint-${uid}`}
              onblur={() => checkDates(true)}
            /></label
          >
        </div>
        {#if bdayProblem}<p class="bad" id="pc-bday-{uid}">{dateText(bdayProblem, 'birthday')}</p>{/if}
        {#if sinceProblem}<p class="bad" id="pc-since-{uid}">{dateText(sinceProblem, 'since')}</p>{/if}
        {#if !bdayProblem && !sinceProblem}<p class="hint" id="pc-datehint-{uid}">{t('reg.dateHint')}</p>{/if}
        <label class="col">{t('reg.notes')} <textarea bind:value={edit.notes} rows="4"></textarea></label>
        {#if person.id}
          <p class="hint">{device ? t('reg.hasAppAs', { device }) : t('reg.noApp')}</p>
        {/if}
      </div>
    </div>
    <div class="row">
      <button type="submit" class="primary">{t('common.save')}</button>
      <button type="button" onclick={onclose}>{t('common.cancel')}</button>
      {#if edit.email}<button type="button" class="link" onclick={() => invoke('conductor_open_mail', { url: `mailto:${encodeURIComponent(edit.email)}` })}>{t('reg.mailOne', { name: edit.name })}</button>{/if}
      <span class="fill"></span>
      {#if person.id}<button type="button" class="danger" onclick={() => ondelete(person)}>{t('common.delete')}</button>{/if}
    </div>
  </form>
</section>

<style>
  /* Fixed to the window, not the register: free to go anywhere on top. */
  .pcard {
    position: fixed;
    /* Starts below the register's title and its Members | Groups switch. */
    top: calc(4vh + 7.5rem + var(--off));
    left: calc(50vw - min(24rem, 48vw) + var(--off));
    width: min(48rem, 96vw);
    max-height: calc(100vh - 4vh - 9rem);
    display: flex;
    flex-direction: column;
    border-radius: 1rem;
    background: var(--bg);
    -webkit-backdrop-filter: none;
    backdrop-filter: none;
    box-shadow: 0 0.75rem 2.5rem rgba(0, 0, 0, 0.28);
    will-change: transform;
  }
  .pcard.dragging {
    box-shadow: 0 1.25rem 3.5rem rgba(0, 0, 0, 0.36);
  }
  .titlebar {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.25rem 0.5rem 0.25rem 0.25rem;
    border-bottom: 1px solid var(--glass-border);
    cursor: grab;
    touch-action: none;
    user-select: none;
    -webkit-user-select: none;
  }
  .dragging .titlebar {
    cursor: grabbing;
  }
  h3 {
    margin: 0;
    flex: 1;
    font-size: 1.0625rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .grip,
  .x {
    min-width: 2.75rem;
    min-height: 2.75rem;
    padding: 0;
    background: none;
    border: none;
    border-radius: 0.5rem;
    font-size: 1.25rem;
    color: var(--ink-muted);
  }
  .grip {
    cursor: grab;
  }
  .form {
    overflow: auto;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
    padding: 0.75rem 1rem 1rem;
  }
  .cols {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(18rem, 1fr));
    gap: 0.75rem 1.5rem;
    align-items: start;
  }
  .col1,
  .col2 {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    min-width: 0;
  }
  label {
    display: flex;
    gap: 0.375rem;
    align-items: center;
  }
  label.col {
    flex-direction: column;
    align-items: stretch;
    gap: 0.25rem;
    flex: 1;
    min-width: 0;
  }
  label.narrow {
    flex: 0 0 7rem;
  }
  input,
  select,
  textarea {
    font: inherit;
  }
  .two {
    display: flex;
    gap: 0.5rem;
  }
  .hint {
    margin: 0;
    font-size: 0.8125rem;
    color: var(--ink-muted);
  }
  .bad {
    margin: 0;
    font-size: 0.8125rem;
    color: var(--danger, #b00020);
  }
  input[aria-invalid='true'] {
    border-color: var(--danger, #b00020);
    box-shadow: 0 0 0 1px var(--danger, #b00020);
  }
  fieldset.grps {
    border: 1px solid var(--glass-border);
    border-radius: 0.75rem;
    padding: 0.5rem 0.75rem 0.75rem;
    margin: 0;
    display: flex;
    flex-direction: column;
    gap: 0.375rem;
  }
  fieldset.grps legend {
    font-size: 0.8125rem;
    font-weight: 600;
    padding: 0 0.25rem;
  }
  label.grow span {
    flex: 1;
    min-width: 0;
  }
  label.grow select {
    flex: 0 1 12rem;
    min-width: 0;
  }
  .row {
    display: flex;
    gap: 0.5rem;
    align-items: center;
    flex-wrap: wrap;
  }
  .fill {
    flex: 1;
  }
  button.primary {
    background: var(--accent);
    color: var(--accent-ink);
  }
  /* In a window of its own: the window is the card. */
  .pcard.windowed {
    position: static;
    width: auto;
    max-height: none;
    border: none;
    border-radius: 0;
    box-shadow: none;
    transform: none !important;
  }
  .windowed .titlebar {
    cursor: default;
    padding: 0.75rem 1rem 0.5rem;
  }
  .windowed h3 {
    font-size: 1.375rem;
  }
  /* Narrow window: the card fills the register and stays put. */
  @media (max-width: 52rem) {
    .pcard:not(.windowed) {
      inset: 0.5rem;
      top: 0.5rem;
      left: 0.5rem;
      width: auto;
      max-height: none;
      transform: none !important;
    }
    .grip {
      display: none;
    }
    .titlebar {
      cursor: default;
      padding-left: 0.75rem;
    }
  }
  @media (prefers-reduced-motion: no-preference) {
    .pcard {
      transition: box-shadow 0.15s;
    }
  }
</style>
