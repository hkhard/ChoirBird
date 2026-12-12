<script lang="ts">
  // COND-23: one person of the member register in a native window of their
  // own (Conductor > Member Register, then a name). The window is free of
  // the main window: put two people side by side, or on another screen.
  // Saving tells every window (`register-changed`), so the register and
  // other person windows show the change.
  import { untrack } from 'svelte'
  import { listen } from '@tauri-apps/api/event'
  import { api, type ConductorInfo, type Group, type Person, type Roster } from './api'
  import { t, regError } from './i18n.svelte'
  import { confirmBox, dialog } from './prompts.svelte'
  import Dialog from './Dialog.svelte'
  import PersonCard from './PersonCard.svelte'

  let { id, choir }: { id: string; choir: string } = $props()

  let person: Person | null = $state(null)
  let groups: Group[] = $state([])
  let info: ConductorInfo | null = $state(null)
  let roster: Roster | null = $state(null)
  let msg = $state('')
  let err = $state(false)
  let gone = $state(false)

  function say(m: string, bad = false) {
    msg = m
    err = bad
  }

  function blank(): Person {
    return { id: '', choir: untrack(() => choir), name: '', part: '', phone: '', email: '', street: '', postcode: '', city: '', birthday: '', since: '', status: 'active', notes: '', member_id: '', groups: [], updated: 0 }
  }

  async function load() {
    const [list, gs] = await Promise.all([api.registerList(), api.registerGroups()])
    groups = gs
    if (!person) {
      const p = id ? list.find((x) => x.id === id) : blank()
      if (!p) gone = true
      else person = { ...p, groups: p.groups ?? [] }
    }
  }
  load().catch((e) => say(regError(e), true))
  api
    .conductorInfo()
    .then((i) => {
      info = i
      const c = person?.choir || choir
      if (i.registered && c && !i.choirs.find((x) => x.choir_id === c)?.local) api.conductorRoster(c).then((r) => (roster = r)).catch(() => {})
    })
    .catch(() => {})
  // New groups made in the register show here; the person stays as typed.
  listen('register-changed', () => api.registerGroups().then((g) => (groups = g)).catch(() => {})).catch(() => {})

  $effect(() => {
    const title = person?.id ? person.name : t('reg.new')
    document.title = title
    api.registerWindowTitle(title).catch(() => {})
  })

  function appDevice(p: Person) {
    const live = roster?.members.filter((m) => !m.revoked) ?? []
    const m = live.find((m) => p.member_id && m.member_id === p.member_id) ?? live.find((m) => m.name.trim().toLowerCase() === p.name.trim().toLowerCase())
    return m?.device_name ?? ''
  }

  const close = () => api.registerCloseWindow().catch(() => window.close())

  async function save(p: Person) {
    if (!p.member_id) {
      const live = roster?.members.filter((m) => !m.revoked) ?? []
      p.member_id = live.find((m) => m.name.trim().toLowerCase() === p.name.trim().toLowerCase())?.member_id ?? ''
    }
    try {
      const saved = await api.registerSave(p)
      say(t('reg.saved', { name: saved.name }))
      await close()
    } catch (e) {
      say(regError(e), true)
    }
  }

  async function remove(p: Person) {
    if (!(await confirmBox(t('reg.deleteAsk', { name: p.name })))) return
    try {
      await api.registerDelete(p.id)
      await close()
    } catch (e) {
      say(regError(e), true)
    }
  }

  function key(e: KeyboardEvent) {
    if (e.key !== 'Escape' || dialog.current) return
    void close()
  }
</script>

<svelte:window onkeydown={key} />
<main class="pwin">
  {#if gone}
    <p class="msg err">{t('reg.goneWindow')}</p>
  {:else if person}
    <PersonCard
      {person}
      {groups}
      choirs={info?.choirs ?? []}
      z={1}
      offset={0}
      windowed
      {appDevice}
      onsave={save}
      ondelete={remove}
      onclose={close}
      onfront={() => {}}
      onmissingname={() => say(t('reg.needName'), true)}
    />
  {/if}
  {#if msg}<p role="status" class="msg" class:err>{msg}</p>{/if}
</main>
<Dialog />

<style>
  .pwin {
    min-height: 100vh;
    display: flex;
    flex-direction: column;
    background: var(--bg);
  }
  .msg {
    margin: 0 1rem 1rem;
    font-size: 0.875rem;
  }
  .msg.err {
    color: var(--danger, #b00020);
  }
</style>
