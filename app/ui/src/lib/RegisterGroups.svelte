<script lang="ts">
  // COND-23: the register's Groups view: every group of the choir (board,
  // party committee ...) as a card with its roles in order, who holds each
  // (or "Vacant"), and the plain members. Groups are created, renamed, given
  // roles and removed here; people are added to a group, moved to another
  // role and taken out of it here too.
  import { api, type ConductorChoir, type Group, type Person } from './api'
  import { t, i18n, regError } from './i18n.svelte'
  import { confirmBox } from './prompts.svelte'
  import { invoke } from '@tauri-apps/api/core'

  let {
    choir,
    choirs,
    people,
    groups,
    reload,
    say,
    openPerson,
  }: {
    /** The choir in the register's filter ('' all choirs). */
    choir: string
    choirs: ConductorChoir[]
    people: Person[]
    groups: Group[]
    reload: () => Promise<void>
    say: (m: string, bad?: boolean) => void
    openPerson: (p: Person) => void
  } = $props()

  /** The choirs whose groups are shown. */
  const shownChoirs = $derived(choir ? choirs.filter((c) => c.choir_id === choir) : choirs)
  const many = $derived(shownChoirs.length > 1)

  /** The group being edited ('' a new one), with its draft. */
  let editing: { id: string; choir: string; name: string; roles: string } | null = $state(null)
  /** Per group: the person and role chosen in its "Add" row. */
  let adding: Record<string, { person: string; role: string }> = $state({})
  const addOf = (id: string) => adding[id] ?? { person: '', role: '' }
  function setAdd(id: string, v: Partial<{ person: string; role: string }>) {
    adding[id] = { ...addOf(id), ...v }
  }

  function holders(g: Group, role: string) {
    return people
      .filter((p) => p.choir === g.choir && p.groups.some((m) => m.group === g.id && m.role.toLowerCase() === role.toLowerCase()))
      .sort((a, b) => a.name.localeCompare(b.name, i18n.lang))
  }
  function inGroup(g: Group) {
    return people.filter((p) => p.groups.some((m) => m.group === g.id))
  }
  /** Roles held that the group no longer lists (renamed or removed roles). */
  function strayRoles(g: Group) {
    const known = new Set(g.roles.map((r) => r.toLowerCase()))
    return [...new Set(inGroup(g).map((p) => p.groups.find((m) => m.group === g.id)!.role).filter((r) => r && !known.has(r.toLowerCase())))]
  }
  function candidates(g: Group) {
    return people
      .filter((p) => p.choir === g.choir && p.status !== 'former' && !p.groups.some((m) => m.group === g.id))
      .sort((a, b) => a.name.localeCompare(b.name, i18n.lang))
  }

  function startNew(c: string) {
    editing = { id: '', choir: c, name: '', roles: '' }
    focusName()
  }
  function startEdit(g: Group) {
    editing = { id: g.id, choir: g.choir, name: g.name, roles: g.roles.join('\n') }
    focusName()
  }
  function focusName() {
    queueMicrotask(() => document.querySelector<HTMLInputElement>('.rgroups .gedit input')?.focus())
  }

  async function saveGroup() {
    if (!editing) return
    if (!editing.name.trim()) return say(t('reg.groupNeedName'), true)
    try {
      const g = await api.registerSaveGroup({ id: editing.id, choir: editing.choir, name: editing.name, roles: editing.roles.split('\n'), updated: 0 })
      editing = null
      await reload()
      say(t('reg.groupSaved', { name: g.name }))
    } catch (e) {
      say(regError(e), true)
    }
  }

  async function removeGroup(g: Group) {
    const n = inGroup(g).length
    if (!(await confirmBox(t(n === 1 ? 'reg.groupDeleteAskOne' : n ? 'reg.groupDeleteAskN' : 'reg.groupDeleteAsk', { name: g.name, n })))) return
    try {
      await api.registerDeleteGroup(g.id)
      await reload()
      say(t('reg.groupDeleted', { name: g.name }))
    } catch (e) {
      say(regError(e), true)
    }
  }

  async function addSuggested(c: string) {
    try {
      const added = await api.registerAddSuggestedGroups(c, i18n.lang)
      await reload()
      say(t('reg.groupsAdded', { n: added.length }))
    } catch (e) {
      say(regError(e), true)
    }
  }

  /** Save `p` with its place in `g` set to `role` (null: out of the group). */
  async function place(p: Person, g: Group, role: string | null) {
    const rest = p.groups.filter((m) => m.group !== g.id)
    const next: Person = { ...$state.snapshot(p), groups: role === null ? rest : [...rest, { group: g.id, role }] } as Person
    try {
      await api.registerSave(next)
      await reload()
      say(role === null ? t('reg.leftGroup', { name: p.name, group: g.name }) : t('reg.inGroup', { name: p.name, group: g.name, role: role || t('reg.plainMember') }))
    } catch (e) {
      say(regError(e), true)
    }
  }

  async function addTo(g: Group) {
    const a = addOf(g.id)
    const p = people.find((x) => x.id === a.person)
    if (!p) return say(t('reg.choosePerson'), true)
    await place(p, g, a.role)
    setAdd(g.id, { person: '' })
  }

  /** "Vacant": the Add row of the group, set to that role. */
  function fill(g: Group, role: string) {
    setAdd(g.id, { role })
    queueMicrotask(() => document.querySelector<HTMLSelectElement>(`form[data-group="${g.id}"] select`)?.focus())
  }

  async function mailGroup(g: Group) {
    const url = await api.registerMailto(inGroup(g).map((p) => p.id)).catch(() => '')
    if (!url) return say(t('reg.noMail'), true)
    await invoke('conductor_open_mail', { url }).catch((e) => say(regError(e), true))
  }
</script>

<div class="rgroups">
  <p class="hint">{t('reg.manageHint')}</p>
  {#each shownChoirs as c (c.choir_id)}
    {@const gs = groups.filter((g) => g.choir === c.choir_id)}
    <section class="choirgroups" aria-labelledby="rg-{c.choir_id}">
      <div class="top">
        <h3 id="rg-{c.choir_id}" class:sr={!many}>{many ? c.name : t('reg.groupsOf', { choir: c.name })}</h3>
        <button class="primary" onclick={() => startNew(c.choir_id)}>{t('reg.newGroup')}</button>
        <!-- Only until the choir has groups; later in Conductor Settings › Choirs. -->
        {#if !gs.length}<button onclick={() => addSuggested(c.choir_id)}>{t('reg.suggested')}</button>{/if}
      </div>
      {#if editing && !editing.id && editing.choir === c.choir_id}
        {@render editor()}
      {/if}
      {#if !gs.length && !(editing && editing.choir === c.choir_id)}
        <p class="empty">{t('reg.noGroups')}</p>
      {/if}
      <div class="cards">
        {#each gs as g (g.id)}
          {@const n = inGroup(g).length}
          <article class="gcard" aria-labelledby="rg-name-{g.id}">
            {#if editing && editing.id === g.id}
              {@render editor()}
            {:else}
              <header>
                <h4 id="rg-name-{g.id}">{g.name} <span class="n">· {t(n === 1 ? 'reg.onePerson' : 'reg.nPeople', { n })}</span></h4>
                <div class="tools">
                  <button onclick={() => startEdit(g)} aria-label={t('reg.editGroup', { name: g.name })}>{t('reg.editShort')}</button>
                  <button onclick={() => mailGroup(g)} disabled={!n} aria-label={t('reg.mailGroup', { name: g.name })}>{t('reg.mailShort')}</button>
                  <button class="danger" onclick={() => removeGroup(g)} aria-label={t('reg.deleteGroup', { name: g.name })}>{t('common.delete')}</button>
                </div>
              </header>
              <ul class="seats">
                {#each [...g.roles, ...strayRoles(g)] as role (role)}
                  {@const who = holders(g, role)}
                  {#if who.length}
                    {#each who as p (p.id)}
                      {@render seat(g, role, p)}
                    {/each}
                  {:else}
                    <li class="vacant">
                      <span class="role">{role}</span>
                      <button class="who fill" onclick={() => fill(g, role)} aria-label={t('reg.fillRole', { role, group: g.name })}>{t('reg.vacant')}</button>
                    </li>
                  {/if}
                {/each}
                {#each holders(g, '') as p (p.id)}
                  {@render seat(g, '', p)}
                {/each}
              </ul>
              {@const cand = candidates(g)}
              {#if cand.length}
                {@const a = addOf(g.id)}
                <form class="addrow" data-group={g.id} onsubmit={(e) => (e.preventDefault(), addTo(g))} aria-label={t('reg.addToGroup', { name: g.name })}>
                  <select value={a.person} onchange={(e) => setAdd(g.id, { person: e.currentTarget.value })} aria-label={t('reg.person')}>
                    <option value="">{t('reg.choosePersonOpt')}</option>
                    {#each cand as p (p.id)}<option value={p.id}>{p.name}{p.part ? ` (${p.part})` : ''}</option>{/each}
                  </select>
                  <select value={a.role} onchange={(e) => setAdd(g.id, { role: e.currentTarget.value })} aria-label={t('reg.role')}>
                    <option value="">{t('reg.plainMember')}</option>
                    {#each g.roles as r (r)}<option value={r}>{r}</option>{/each}
                  </select>
                  <button type="submit">{t('reg.addShort')}</button>
                </form>
              {/if}
            {/if}
          </article>
        {/each}
      </div>
    </section>
  {/each}
</div>

{#snippet seat(g: Group, role: string, p: Person)}
  <li>
    <span class="role">{role || t('reg.plainMember')}</span>
    <button class="who name" onclick={() => openPerson(p)} aria-label={t('reg.edit', { name: p.name })}>{p.name}</button>
    <span class="ctl">
    <select value={role} onchange={(e) => place(p, g, e.currentTarget.value)} aria-label={t('reg.roleOf', { name: p.name, group: g.name })}>
      <option value="">{t('reg.plainMember')}</option>
      {#each g.roles as r (r)}<option value={r}>{r}</option>{/each}
      {#if role && !g.roles.some((r) => r.toLowerCase() === role.toLowerCase())}<option value={role}>{role}</option>{/if}
    </select>
    <button class="x" onclick={() => place(p, g, null)} aria-label={t('reg.removeFromGroup', { name: p.name, group: g.name })}>×</button>
    </span>
  </li>
{/snippet}

{#snippet editor()}
  {#if editing}
    <form class="gedit" onsubmit={(e) => (e.preventDefault(), saveGroup())} aria-label={editing.id ? t('reg.editGroup', { name: editing.name }) : t('reg.newGroup')}>
      {#if !editing.id && !choir && choirs.length > 1}
        <label class="col"
          >{t('reg.choir')}
          <select bind:value={editing.choir}>{#each choirs as c (c.choir_id)}<option value={c.choir_id}>{c.name}</option>{/each}</select>
        </label>
      {/if}
      <label class="col">{t('reg.groupName')} <input bind:value={editing.name} autocomplete="off" aria-required="true" /></label>
      <label class="col"
        >{t('reg.groupRoles')}
        <textarea bind:value={editing.roles} rows="5" aria-describedby="rg-roleshint"></textarea>
      </label>
      <p class="hint" id="rg-roleshint">{t('reg.groupRolesHint')}</p>
      <div class="row">
        <button type="submit" class="primary">{t('common.save')}</button>
        <button type="button" onclick={() => (editing = null)}>{t('common.cancel')}</button>
      </div>
    </form>
  {/if}
{/snippet}

<style>
  .rgroups {
    overflow: auto;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
  }
  .top {
    display: flex;
    gap: 0.5rem;
    align-items: center;
    flex-wrap: wrap;
  }
  .top h3 {
    margin: 0 auto 0 0;
    font-size: 1rem;
  }
  .sr {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
  .cards {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(22rem, 1fr));
    gap: 0.75rem;
    margin-top: 0.5rem;
  }
  .gcard {
    border: 1px solid var(--glass-border);
    border-radius: 0.875rem;
    padding: 0.625rem 0.75rem;
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }
  .gcard header {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    flex-wrap: wrap;
  }
  .gcard h4 {
    margin: 0 auto 0 0;
    font-size: 1.0625rem;
  }
  .n {
    font-weight: 400;
    font-size: 0.875rem;
    color: var(--ink-muted);
  }
  .tools {
    display: flex;
    gap: 0.25rem;
  }
  .tools button {
    font-size: 0.875rem;
  }
  .seats {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
  }
  .seats li {
    display: grid;
    grid-template-columns: minmax(5rem, 8rem) minmax(0, 1fr) auto;
    align-items: center;
    gap: 0.375rem;
    border-bottom: 1px solid var(--glass-border);
    min-height: 2.75rem;
  }
  .ctl {
    display: flex;
    align-items: center;
    gap: 0.25rem;
  }
  .seats li.vacant {
    grid-template-columns: minmax(5rem, 8rem) minmax(0, 1fr);
  }
  button.fill {
    background: none;
    border: none;
    text-align: left;
    padding: 0.375rem 0;
    min-height: 2.75rem;
    font: inherit;
    font-style: italic;
    color: var(--ink-muted);
    cursor: pointer;
  }
  button.fill:hover {
    text-decoration: underline;
  }
  .role {
    font-size: 0.8125rem;
    color: var(--accent);
    font-weight: 600;
  }
  button.name,
  button.fill {
    justify-self: start;
  }
  button.name {
    background: none;
    border: none;
    padding: 0.375rem 0;
    min-height: 2.75rem;
    font: inherit;
    font-weight: 600;
    color: inherit;
    text-align: left;
    cursor: pointer;
  }
  button.name:hover {
    text-decoration: underline;
  }
  .seats select {
    max-width: 7.5rem;
  }
  button.x {
    min-width: 2.75rem;
    min-height: 2.75rem;
    font-size: 1.25rem;
    line-height: 1;
  }
  .addrow {
    display: flex;
    gap: 0.375rem;
    flex-wrap: wrap;
  }
  .addrow select:first-child {
    flex: 1;
    min-width: 8rem;
  }
  .gedit {
    display: flex;
    flex-direction: column;
    gap: 0.375rem;
    padding: 0.625rem 0.75rem;
    border-radius: 0.875rem;
    border: 1px solid var(--accent);
  }
  .row {
    display: flex;
    gap: 0.5rem;
  }
  .col {
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
  }
  .empty {
    color: var(--ink-muted);
  }
  button.primary {
    background: var(--accent);
    color: var(--accent-ink);
  }
  select,
  input,
  textarea {
    font: inherit;
  }
</style>
