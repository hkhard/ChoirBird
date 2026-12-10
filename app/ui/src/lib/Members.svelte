<script lang="ts">
  // COND-23: ConductorBird's member register. Opened from the Conductor menu
  // (Conductor > Member Register…), never from a button in the window. The
  // register is only on the conductor's computers (library `Members/`).
  import { api, type ConductorInfo, type Group, type Person, type Roster } from './api'
  import { t, i18n } from './i18n.svelte'
  import { confirmBox, dialog } from './prompts.svelte'
  import { invoke } from '@tauri-apps/api/core'

  let { onclose }: { onclose: () => void } = $props()

  const PARTS = ['S1', 'S2', 'A1', 'A2', 'T1', 'T2', 'B1', 'B2']
  const NO_CHOIR = '-'
  /** The part filter for people with no part (`part` '' means all parts). */
  const NO_PART = '\u0000'

  let people: Person[] = $state([])
  /** Groups besides the voice parts (board, committees ...), all choirs. */
  let allGroups: Group[] = $state([])
  /** The group filter ('' none): shows the group's people by role. */
  let grp = $state('')
  /** The "Groups and roles" panel: editable copies of one choir's groups. */
  let manage: { choir: string; drafts: { id: string; name: string; roles: string; n: number }[] } | null = $state(null)
  const NOT_IN = '\u0001'
  let info: ConductorInfo | null = $state(null)
  /** Server choirs' rosters (who joined in ChoirBird), by choir id. */
  let rosters: Record<string, Roster> = $state({})
  let loaded = $state(false)
  let msg = $state('')
  let err = $state(false)

  // Filters.
  let choir = $state('')
  let query = $state('')
  let part = $state('')
  let showAll = $state(false)

  /** The person being edited (a copy), or null. */
  let edit: Person | null = $state(null)
  let nameEl: HTMLInputElement | undefined = $state()

  function say(m: string, bad = false) {
    msg = m
    err = bad
  }

  async function load() {
    const [list, gs] = await Promise.all([api.registerList(), api.registerGroups()])
    people = list.map((p) => ({ ...p, groups: p.groups ?? [] }))
    allGroups = gs
    loaded = true
  }

  async function loadInfo() {
    info = await api.conductorInfo()
    if (info.choirs.length === 1 && !choir) choir = info.choirs[0].choir_id
    if (!info.registered) return
    for (const c of info.choirs.filter((c) => !c.local)) {
      api
        .conductorRoster(c.choir_id)
        .then((r) => (rosters[c.choir_id] = r))
        .catch(() => {})
    }
  }

  load().catch((e) => say(String(e), true))
  loadInfo().catch(() => {})

  /** Sort key as in `cantor_choir::register::part_rank`. */
  function rank(p: string): [number, number, string] {
    const s = p.trim()
    if (!s) return [9, 0, '']
    const letters = s.replace(/\d/g, '')
    const num = Number(s.replace(/\D/g, '')) || 0
    const g = { S: 0, Mz: 1, A: 2, T: 3, Bar: 4, B: 5 }[letters]
    return g === undefined ? [6, 0, s.toLowerCase()] : [g, num, '']
  }
  function cmpPart(a: string, b: string) {
    const x = rank(a)
    const y = rank(b)
    return x[0] - y[0] || x[1] - y[1] || x[2].localeCompare(y[2])
  }

  const choirName = (id: string) => info?.choirs.find((c) => c.choir_id === id)?.name ?? ''
  const inChoir = $derived(people.filter((p) => !choir || (choir === NO_CHOIR ? !p.choir : p.choir === choir)))
  const active = $derived(inChoir.filter((p) => showAll || p.status === 'active'))
  /** Parts present, with how many sing them (active people). */
  const counts = $derived.by(() => {
    const m = new Map<string, number>()
    for (const p of inChoir.filter((p) => p.status === 'active')) m.set(p.part, (m.get(p.part) ?? 0) + 1)
    return [...m.entries()].sort((a, b) => cmpPart(a[0], b[0]))
  })
  const shown = $derived.by(() => {
    const q = query.trim().toLowerCase()
    const qd = q.replace(/\D/g, '')
    return active.filter((p) => {
      if (part && p.part !== (part === NO_PART ? '' : part)) return false
      if (grp && !p.groups.some((m) => m.group === grp)) return false
      if (!q) return true
      const hay = [p.name, p.email, p.city, p.street, p.part, p.notes].join(' ').toLowerCase()
      return hay.includes(q) || (qd.length >= 3 && p.phone.replace(/\D/g, '').includes(qd))
    })
  })
  /** The groups of the choir in the filter (all choirs': every group). */
  const choirGroups = $derived(allGroups.filter((g) => !choir || g.choir === choir))
  const groupById = $derived(new Map(allGroups.map((g) => [g.id, g])))
  const groupLabel = (g: Group) => (!choir && (info?.choirs.length ?? 0) > 1 ? `${g.name} (${choirName(g.choir)})` : g.name)
  /** People (active, or all) in a group. */
  const inGroup = (id: string) => inChoir.filter((p) => (showAll || p.status === 'active') && p.groups.some((m) => m.group === id)).length
  /** Shown people in sections: by part, or by role when a group is chosen
   * (its roles in their order, plain members last). */
  const sections = $derived.by(() => {
    const g = grp ? groupById.get(grp) : undefined
    if (g) {
      const m = new Map<string, Person[]>()
      for (const p of shown) {
        const role = p.groups.find((x) => x.group === g.id)?.role ?? ''
        m.set(role, [...(m.get(role) ?? []), p])
      }
      const rank = (r: string) => (r ? (g.roles.findIndex((x) => x.toLowerCase() === r.toLowerCase()) + 1 || g.roles.length + 1) : 1e9)
      return [...m.entries()].sort((a, b) => rank(a[0]) - rank(b[0]) || a[0].localeCompare(b[0])).map(([r, list]) => [r || t('reg.plainMember'), list] as [string, Person[]])
    }
    const m = new Map<string, Person[]>()
    for (const p of shown) m.set(p.part, [...(m.get(p.part) ?? []), p])
    return [...m.entries()].sort((a, b) => cmpPart(a[0], b[0])).map(([p, list]) => [p || t('reg.noPart'), list] as [string, Person[]])
  })
  /** "Styrelse (Ordförande), Festkommitté" for the table. */
  function rolesText(p: Person) {
    return p.groups
      .map((m) => ({ g: groupById.get(m.group), r: m.role }))
      .filter((x) => x.g)
      .sort((a, b) => a.g!.name.localeCompare(b.g!.name))
      .map((x) => (x.r ? `${x.g!.name} (${x.r})` : x.g!.name))
      .join(', ')
  }

  // ---- the person's groups in the form
  const formGroups = $derived(edit ? allGroups.filter((g) => g.choir === edit!.choir) : [])
  function roleOf(id: string) {
    const m = edit?.groups.find((x) => x.group === id)
    return m ? m.role : NOT_IN
  }
  function setRole(id: string, role: string) {
    if (!edit) return
    const rest = edit.groups.filter((x) => x.group !== id)
    edit.groups = role === NOT_IN ? rest : [...rest, { group: id, role }]
  }

  // ---- Groups and roles
  function openManage() {
    edit = null
    const c = choir && choir !== NO_CHOIR ? choir : (info?.choirs[0]?.choir_id ?? '')
    manage = { choir: c, drafts: [] }
    draftsFor(c)
    say('')
  }
  function draftsFor(c: string) {
    if (!manage) return
    manage.choir = c
    manage.drafts = allGroups
      .filter((g) => g.choir === c)
      .map((g) => ({ id: g.id, name: g.name, roles: g.roles.join('\n'), n: people.filter((p) => p.groups.some((m) => m.group === g.id)).length }))
  }
  function newGroup() {
    manage?.drafts.push({ id: '', name: '', roles: '', n: 0 })
    queueMicrotask(() => [...document.querySelectorAll<HTMLInputElement>('.manage .gname')].at(-1)?.focus())
  }
  async function saveGroup(d: { id: string; name: string; roles: string }) {
    if (!manage) return
    if (!d.name.trim()) return say(t('reg.groupNeedName'), true)
    try {
      const g = await api.registerSaveGroup({ id: d.id, choir: manage.choir, name: d.name, roles: d.roles.split('\n'), updated: 0 })
      await load()
      draftsFor(manage.choir)
      say(t('reg.groupSaved', { name: g.name }))
    } catch (e) {
      say(String(e), true)
    }
  }
  async function deleteGroup(d: { id: string; name: string; n: number }) {
    if (!manage) return
    if (!d.id) {
      manage.drafts = manage.drafts.filter((x) => x !== d)
      return
    }
    if (!(await confirmBox(t(d.n ? 'reg.groupDeleteAskN' : 'reg.groupDeleteAsk', { name: d.name, n: d.n })))) return
    try {
      await api.registerDeleteGroup(d.id)
      if (grp === d.id) grp = ''
      await load()
      draftsFor(manage.choir)
      say(t('reg.groupDeleted', { name: d.name }))
    } catch (e) {
      say(String(e), true)
    }
  }
  async function addSuggested() {
    if (!manage) return
    try {
      const added = await api.registerAddSuggestedGroups(manage.choir, i18n.lang)
      await load()
      draftsFor(manage.choir)
      say(t('reg.groupsAdded', { n: added.length }))
    } catch (e) {
      say(String(e), true)
    }
  }

  /** The ChoirBird member this person is (linked, or the same name). */
  function appMember(p: Person) {
    const r = rosters[p.choir]
    if (!r) return null
    const live = r.members.filter((m) => !m.revoked)
    return live.find((m) => p.member_id && m.member_id === p.member_id) ?? live.find((m) => m.name.trim().toLowerCase() === p.name.trim().toLowerCase()) ?? null
  }

  function blank(): Person {
    return {
      id: '',
      choir: choir && choir !== NO_CHOIR ? choir : (info?.choirs[0]?.choir_id ?? ''),
      name: '',
      part: part === NO_PART ? '' : part,
      phone: '',
      email: '',
      street: '',
      postcode: '',
      city: '',
      birthday: '',
      since: '',
      status: 'active',
      notes: '',
      member_id: '',
      groups: grp ? [{ group: grp, role: '' }] : [],
      updated: 0,
    }
  }

  function open(p: Person | null) {
    manage = null
    edit = p ? { ...p, groups: p.groups.map((m) => ({ ...m })) } : blank()
    say('')
    queueMicrotask(() => nameEl?.focus())
  }

  async function save() {
    if (!edit) return
    if (!edit.name.trim()) {
      say(t('reg.needName'), true)
      nameEl?.focus()
      return
    }
    // Link to the ChoirBird member of the same name, once.
    if (!edit.member_id) edit.member_id = appMember(edit)?.member_id ?? ''
    try {
      const saved = await api.registerSave($state.snapshot(edit) as Person)
      await load()
      edit = null
      say(t('reg.saved', { name: saved.name }))
    } catch (e) {
      say(String(e), true)
    }
  }

  async function remove() {
    if (!edit?.id) return
    const name = edit.name
    if (!(await confirmBox(t('reg.deleteAsk', { name })))) return
    try {
      await api.registerDelete(edit.id)
      edit = null
      await load()
      say(t('reg.deleted', { name }))
    } catch (e) {
      say(String(e), true)
    }
  }

  async function importCsv() {
    try {
      const r = await api.registerImport(choir === NO_CHOIR ? '' : choir || (info?.choirs[0]?.choir_id ?? ''))
      if (!r) return
      await load()
      const bits = [t('reg.imported', { added: r.added })]
      if (r.duplicates) bits.push(t('reg.importedDup', { n: r.duplicates }))
      if (r.nameless) bits.push(t('reg.importedNameless', { n: r.nameless }))
      if (r.unknown.length) bits.push(t('reg.importedUnknown', { cols: r.unknown.join(', ') }))
      say(bits.join(' '))
    } catch (e) {
      say(String(e), true)
    }
  }

  /** Server choirs (in the choir filter, or all) whose ChoirBird members
   * are not all in the register yet, with how many are missing. */
  const fromApp = $derived.by(() => {
    const out: { choir: string; n: number }[] = []
    for (const [id, r] of Object.entries(rosters)) {
      if (choir && choir !== id) continue
      const here = people.filter((p) => p.choir === id)
      const n = r.members.filter(
        (m) => !m.revoked && m.name.trim() && !here.some((p) => p.member_id === m.member_id || (!p.member_id && p.name.trim().toLowerCase() === m.name.trim().toLowerCase())),
      ).length
      if (n) out.push({ choir: id, n })
    }
    return out
  })
  const fromAppN = $derived(fromApp.reduce((a, c) => a + c.n, 0))

  async function addFromApp() {
    try {
      let added = 0
      for (const c of fromApp) added += (await api.registerFromApp(c.choir)).added
      await load()
      say(t('reg.fromAppDone', { n: added }))
    } catch (e) {
      say(String(e), true)
    }
  }

  async function saveTemplate() {
    try {
      const path = await api.registerTemplate(i18n.lang)
      if (path) say(t('reg.templateSaved', { path }))
    } catch (e) {
      say(String(e), true)
    }
  }

  async function exportCsv() {
    try {
      const path = await api.registerExport(choir === NO_CHOIR ? '' : choir, i18n.lang)
      if (path) say(t('reg.exported', { path }))
    } catch (e) {
      say(String(e), true)
    }
  }

  async function mailShown() {
    const url = await api.registerMailto(shown.map((p) => p.id)).catch(() => '')
    if (!url) return say(t('reg.noMail'), true)
    await invoke('conductor_open_mail', { url }).catch((e) => say(String(e), true))
  }

  function key(e: KeyboardEvent) {
    // A question (delete?) on top answers its own Escape.
    if (e.key !== 'Escape' || dialog.current) return
    e.stopPropagation()
    if (edit) edit = null
    else if (manage) manage = null
    else onclose()
  }
</script>

<svelte:window onkeydown={key} />
<div class="sheetbg" role="presentation" onclick={onclose}></div>
<div class="register glass" role="dialog" aria-modal="true" aria-labelledby="reg-title" tabindex="-1">
  <header>
    <h2 id="reg-title">{t('reg.title')}</h2>
    <button class="close" onclick={onclose}>{t('common.close')}</button>
  </header>
  <p class="hint">{t('reg.privacy')}</p>

  <div class="bar">
    {#if info && info.choirs.length}
      <label
        >{t('reg.choir')}
        <select bind:value={choir}>
          <option value="">{t('reg.allChoirs')}</option>
          {#each info.choirs as c (c.choir_id)}<option value={c.choir_id}>{c.name}</option>{/each}
          <option value={NO_CHOIR}>{t('reg.noChoir')}</option>
        </select>
      </label>
    {/if}
    <input class="search" type="search" bind:value={query} placeholder={t('reg.search')} aria-label={t('reg.search')} />
    <label
      >{t('reg.status')}
      <select bind:value={showAll}>
        <option value={false}>{t('reg.showActive')}</option>
        <option value={true}>{t('reg.showAll')}</option>
      </select>
    </label>
  </div>

  <div class="parts" role="group" aria-label={t('reg.colPart')}>
    <button class="chip" class:on={!part} aria-pressed={!part} onclick={() => (part = '')}>{t('reg.allParts')} · {inChoir.filter((p) => p.status === 'active').length}</button>
    {#each counts as [p, n] (p)}
      {@const k = p || NO_PART}
      <button class="chip" class:on={part === k} aria-pressed={part === k} onclick={() => (part = part === k ? '' : k)}
        >{t('reg.partCount', { part: p || t('reg.noPart'), n })}</button
      >
    {/each}
  </div>

  <div class="parts groups" role="group" aria-label={t('reg.groups')}>
    {#each choirGroups as g (g.id)}
      <button class="chip" class:on={grp === g.id} aria-pressed={grp === g.id} onclick={() => (grp = grp === g.id ? '' : g.id)}>{groupLabel(g)} · {inGroup(g.id)}</button>
    {/each}
    <button class="chip ghost" onclick={openManage} disabled={!info?.choirs.length}>{t('reg.manageGroups')}</button>
  </div>

  <div class="actions">
    <button class="primary" onclick={() => open(null)}>{t('reg.add')}</button>
    {#if fromAppN}<button onclick={addFromApp}>{t('reg.fromApp', { n: fromAppN })}</button>{/if}
    <button onclick={importCsv}>{t('reg.import')}</button>
    <button onclick={saveTemplate}>{t('reg.template')}</button>
    <button onclick={exportCsv} disabled={!people.length}>{t('reg.export')}</button>
    <button onclick={mailShown} disabled={!shown.length}>{t('reg.mail', { n: shown.length })}</button>
    <span class="count">{t('reg.count', { n: shown.length })}</span>
  </div>

  <div class="body" class:editing={!!edit || !!manage}>
    <div class="list">
      {#if loaded && !people.length}
        <p class="empty">{t('reg.empty')}</p>
      {:else if loaded && !shown.length}
        <p class="empty">{t('reg.noHits')}</p>
      {:else}
        <table>
          <thead>
            <tr>
              <th scope="col">{t('reg.colName')}</th>
              <th scope="col">{t('reg.colPart')}</th>
              <th scope="col">{t('reg.colPhone')}</th>
              <th scope="col" class="wide">{t('reg.colEmail')}</th>
              <th scope="col" class="wide">{t('reg.colCity')}</th>
              <th scope="col" class="wide">{t('reg.colGroups')}</th>
              <th scope="col">{t('reg.colApp')}</th>
            </tr>
          </thead>
          {#each sections as [label, list] (label)}
            <tbody>
              <tr class="group"><th scope="rowgroup" colspan="7">{label} · {list.length}</th></tr>
              {#each list as m (m.id)}
                {@const app = appMember(m)}
                <tr class:sel={edit?.id === m.id} class:off={m.status !== 'active'}>
                  <td
                    ><button class="name" onclick={() => open(m)} aria-label={t('reg.edit', { name: m.name })}>{m.name}</button
                    >{#if m.status !== 'active'}<span class="st">{t(m.status === 'leave' ? 'reg.leave' : 'reg.former')}</span>{/if}{#if !choir && m.choir}<span class="st">{choirName(m.choir)}</span>{/if}</td
                  >
                  <td>{m.part}</td>
                  <td>{m.phone}</td>
                  <td class="wide">{m.email}</td>
                  <td class="wide">{m.city}</td>
                  <td class="wide roles">{rolesText(m)}</td>
                  <td>{#if app}<span class="app" title={t('reg.hasAppAs', { device: app.device_name })}>✓<span class="sr">{t('reg.hasApp')}</span></span>{/if}</td>
                </tr>
              {/each}
            </tbody>
          {/each}
        </table>
      {/if}
    </div>

    {#if edit}
      <form class="form" onsubmit={(e) => (e.preventDefault(), save())} aria-label={edit.id ? t('reg.edit', { name: edit.name }) : t('reg.new')}>
        <button type="button" class="back link" onclick={() => (edit = null)}>‹ {t('reg.back')}</button>
        <h3>{edit.id ? edit.name : t('reg.new')}</h3>
        <label class="col">{t('reg.name')} <input bind:this={nameEl} bind:value={edit.name} autocomplete="off" aria-required="true" /></label>
        <div class="two">
          <label class="col"
            >{t('reg.part')}
            <input bind:value={edit.part} list="reg-parts" placeholder="S1" aria-describedby="reg-parthint" />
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
        <p class="hint" id="reg-parthint">{t('reg.partHint')}</p>
        <datalist id="reg-parts">{#each PARTS as p (p)}<option value={p}></option>{/each}</datalist>
        {#if info && info.choirs.length}
          <label class="col"
            >{t('reg.choir')}
            <select bind:value={edit.choir}>
              {#each info.choirs as c (c.choir_id)}<option value={c.choir_id}>{c.name}</option>{/each}
              <option value="">{t('reg.noChoir')}</option>
            </select>
          </label>
        {/if}
        {#if formGroups.length}
          <fieldset class="grps">
            <legend>{t('reg.groupsRoles')}</legend>
            {#each formGroups as g (g.id)}
              <label class="col"
                >{g.name}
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
          <label class="col">{t('reg.phone')} <input type="tel" bind:value={edit.phone} autocomplete="off" /></label>
          <label class="col">{t('reg.email')} <input type="email" bind:value={edit.email} autocomplete="off" /></label>
        </div>
        <label class="col">{t('reg.street')} <input bind:value={edit.street} autocomplete="off" /></label>
        <div class="two">
          <label class="col">{t('reg.postcode')} <input bind:value={edit.postcode} autocomplete="off" /></label>
          <label class="col">{t('reg.city')} <input bind:value={edit.city} autocomplete="off" /></label>
        </div>
        <div class="two">
          <label class="col">{t('reg.birthday')} <input bind:value={edit.birthday} placeholder="1980-05-17" autocomplete="off" /></label>
          <label class="col">{t('reg.since')} <input bind:value={edit.since} placeholder="2019" autocomplete="off" /></label>
        </div>
        <label class="col">{t('reg.notes')} <textarea bind:value={edit.notes} rows="3"></textarea></label>
        {#if edit.id}
          {@const app = appMember(edit)}
          <p class="hint">{app ? t('reg.hasAppAs', { device: app.device_name }) : t('reg.noApp')}</p>
        {/if}
        <div class="row">
          <button type="submit" class="primary">{t('common.save')}</button>
          <button type="button" onclick={() => (edit = null)}>{t('common.cancel')}</button>
          {#if edit.email}<button type="button" class="link" onclick={() => invoke('conductor_open_mail', { url: `mailto:${encodeURIComponent(edit?.email ?? '')}` })}>{t('reg.mailOne', { name: edit.name })}</button>{/if}
          <span class="grow"></span>
          {#if edit.id}<button type="button" class="danger" onclick={remove}>{t('common.delete')}</button>{/if}
        </div>
      </form>
    {:else if manage}
      <section class="form manage" aria-labelledby="reg-manage-title">
        <button type="button" class="back link" onclick={() => (manage = null)}>‹ {t('reg.back')}</button>
        <h3 id="reg-manage-title">{t('reg.manageTitle')}</h3>
        <p class="hint">{t('reg.manageHint')}</p>
        {#if info && info.choirs.length > 1}
          <label class="col"
            >{t('reg.choir')}
            <select value={manage.choir} onchange={(e) => draftsFor(e.currentTarget.value)}>
              {#each info.choirs as c (c.choir_id)}<option value={c.choir_id}>{c.name}</option>{/each}
            </select>
          </label>
        {/if}
        {#each manage.drafts as d, i (d.id || `new-${i}`)}
          <form class="gcard" onsubmit={(e) => (e.preventDefault(), saveGroup(d))} aria-label={d.name || t('reg.newGroup')}>
            <label class="col">{t('reg.groupName')} <input class="gname" bind:value={d.name} autocomplete="off" aria-required="true" /></label>
            <label class="col"
              >{t('reg.groupRoles')}
              <textarea bind:value={d.roles} rows="4" aria-describedby="reg-roleshint-{i}"></textarea>
            </label>
            <p class="hint" id="reg-roleshint-{i}">{t('reg.groupRolesHint')}{#if d.id} {t('reg.groupPeople', { n: d.n })}{/if}</p>
            <div class="row">
              <button type="submit" class="primary">{t('common.save')}</button>
              <span class="grow"></span>
              <button type="button" class="danger" onclick={() => deleteGroup(d)}>{t('common.delete')}</button>
            </div>
          </form>
        {:else}
          <p class="empty">{t('reg.noGroups')}</p>
        {/each}
        <div class="row">
          <button type="button" onclick={newGroup}>{t('reg.newGroup')}</button>
          <button type="button" onclick={addSuggested}>{t('reg.suggested')}</button>
        </div>
      </section>
    {/if}
  </div>

  {#if msg}<p role="status" class="msg" class:err>{msg}</p>{/if}
</div>

<style>
  .sheetbg {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.3);
    z-index: 40;
  }
  .register {
    position: fixed;
    z-index: 41;
    inset: 4vh max(2vw, calc((100vw - 76rem) / 2));
    padding: 1rem 1.25rem;
    border-radius: 1.125rem;
    display: flex;
    flex-direction: column;
    gap: 0.625rem;
    background: var(--bg);
    -webkit-backdrop-filter: none;
    backdrop-filter: none;
    overflow: hidden;
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 1rem;
  }
  h2,
  h3 {
    margin: 0;
  }
  p {
    margin: 0;
  }
  .hint {
    font-size: 0.8125rem;
    color: var(--ink-muted);
  }
  .bar,
  .actions,
  .row {
    display: flex;
    gap: 0.5rem;
    align-items: center;
    flex-wrap: wrap;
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
  input,
  select,
  textarea {
    font: inherit;
  }
  .search {
    flex: 1;
    min-width: 12rem;
  }
  .parts {
    display: flex;
    gap: 0.375rem;
    flex-wrap: wrap;
  }
  .chip.on {
    background: var(--accent);
    color: var(--accent-ink);
  }
  .count {
    margin-left: auto;
    color: var(--ink-muted);
    font-size: 0.875rem;
  }
  .body {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: 1fr;
    gap: 1rem;
  }
  .body.editing {
    grid-template-columns: minmax(0, 1fr) minmax(18rem, 26rem);
  }
  .list,
  .form {
    overflow: auto;
    min-height: 0;
  }
  table {
    width: 100%;
    border-collapse: collapse;
    font-size: 0.9375rem;
  }
  thead th {
    position: sticky;
    top: 0;
    background: var(--bg);
    text-align: left;
    font-size: 0.8125rem;
    color: var(--ink-muted);
    padding: 0.375rem 0.5rem;
    z-index: 1;
  }
  tr.group th {
    text-align: left;
    padding: 0.75rem 0.5rem 0.25rem;
    font-size: 0.875rem;
    color: var(--accent);
    border-bottom: 1px solid var(--glass-border);
  }
  td {
    padding: 0.25rem 0.5rem;
    border-bottom: 1px solid var(--glass-border);
    vertical-align: middle;
  }
  tr.sel td {
    background: color-mix(in srgb, var(--accent) 12%, transparent);
  }
  tr.off td {
    color: var(--ink-muted);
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
  .st {
    margin-left: 0.5rem;
    font-size: 0.75rem;
    color: var(--ink-muted);
  }
  .app {
    color: var(--accent);
    font-weight: 700;
  }
  .sr {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
  .empty {
    padding: 2rem 0;
    color: var(--ink-muted);
  }
  .form {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    padding: 0.75rem;
    border-radius: 0.875rem;
    border: 1px solid var(--glass-border);
  }
  .two {
    display: flex;
    gap: 0.5rem;
  }
  /* COND-23: groups besides the parts, and the person's roles. */
  .chip.ghost {
    background: none;
    border: 1px dashed var(--glass-border);
  }
  .roles {
    font-size: 0.8125rem;
    color: var(--ink-muted);
  }
  fieldset.grps {
    border: 1px solid var(--glass-border);
    border-radius: 0.75rem;
    padding: 0.5rem 0.75rem 0.75rem;
    margin: 0.25rem 0;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(10rem, 1fr));
    gap: 0.5rem;
  }
  fieldset.grps legend {
    font-size: 0.8125rem;
    font-weight: 600;
    padding: 0 0.25rem;
  }
  .gcard {
    display: flex;
    flex-direction: column;
    gap: 0.375rem;
    padding: 0.625rem 0.75rem;
    border-radius: 0.75rem;
    border: 1px solid var(--glass-border);
  }
  .manage .row {
    display: flex;
    gap: 0.5rem;
    flex-wrap: wrap;
  }
  .grow {
    flex: 1;
  }
  .back {
    display: none;
    align-self: flex-start;
  }
  button.primary {
    background: var(--accent);
    color: var(--accent-ink);
  }
  .msg {
    font-size: 0.875rem;
  }
  .msg.err {
    color: var(--danger, #b00020);
  }
  /* Narrow window: the form takes the place of the list. */
  @media (max-width: 52rem) {
    .body.editing {
      grid-template-columns: 1fr;
    }
    .body.editing .list {
      display: none;
    }
    .back {
      display: inline-block;
    }
    .wide {
      display: none;
    }
  }
</style>
