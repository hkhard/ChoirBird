<script lang="ts">
  // COND-04..08: the choir dialog. ChoirBird: join a choir from the emailed
  // link plus the password or rehearsal code, see joined choirs, fetch new
  // sets, leave. ConductorBird: register, create choirs, show the rehearsal
  // code, invite members (email with the link), manage members, set the
  // shared Dropbox / Google Drive folder.
  import { api, type ConductorInfo, type Membership, type Roster } from './api'
  import { isConductor, appName } from './edition.svelte'
  import { t, i18n, android } from './i18n.svelte'
  import { confirmBox } from './prompts.svelte'
  import { invoke } from '@tauri-apps/api/core'

  let {
    onclose,
    onsynced,
    initialLink = '',
  }: { onclose: () => void; onsynced?: (setlists: string[]) => void; initialLink?: string } = $props()

  let msg = $state('')
  let busy = $state(false)

  async function run(f: () => Promise<void>) {
    busy = true
    msg = ''
    try {
      await f()
    } catch (e) {
      msg = t('choir.failed', { e: String(e) })
    }
    busy = false
  }

  // ------------------------------------------------------------- member
  let memberships: Membership[] = $state([])
  // svelte-ignore state_referenced_locally
  let link = $state(initialLink)
  let secret = $state('')
  const refresh = () => api.choirMemberships().then((m) => (memberships = m))
  refresh().catch(() => {})

  function deviceName() {
    const ua = navigator.userAgent
    return /iPad/.test(ua) ? 'iPad' : /iPhone/.test(ua) ? 'iPhone' : /Android/.test(ua) ? 'Android' : /Mac/.test(ua) ? 'Mac' : 'ChoirBird'
  }

  const join = () =>
    run(async () => {
      const m = await api.choirJoin(link.trim(), secret.trim(), deviceName())
      link = ''
      secret = ''
      await refresh()
      msg = t('choir.joined', { choir: m.choir_name, part: m.part })
      await sync()
    })

  async function sync() {
    const r = await api.choirSync()
    const parts = []
    if (r.imported.length) parts.push(t('choir.synced', { sets: r.imported.join(', ') }))
    else parts.push(t('choir.nothingNew'))
    if (r.errors.length) parts.push(r.errors.join('; '))
    msg = parts.join(' ')
    if (r.setlists.length) onsynced?.(r.setlists)
    await refresh()
  }

  const leave = (m: Membership) =>
    run(async () => {
      if (!(await confirmBox(t('choir.leaveAsk', { choir: m.choir_name })))) return
      await api.choirLeave(m.choir_id)
      await refresh()
    })

  const setMemberFolder = (m: Membership) =>
    run(async () => {
      await api.choirSetFolder(m.choir_id, m.folder ? null : folderInput[m.choir_id] || null)
      await refresh()
    })
  let folderInput: Record<string, string> = $state({})

  // COND-07: join through the choir's shared folder (no server).
  let fj = $state({ folder: '', name: '', part: '' })
  // iOS cannot type paths: the Files picker (Dropbox, Google Drive) instead.
  const touchOS = /iPad|iPhone/.test(navigator.userAgent) || (navigator.maxTouchPoints > 1 && /Macintosh/.test(navigator.userAgent))
  let fjLabel = $state('')
  const pickFolder = () =>
    run(async () => {
      const tok = await api.choirPickFolder()
      if (tok) {
        fj.folder = tok
        fjLabel = t('choir.folderPicked')
      }
    })
  const pickMemberFolder = (m: Membership) =>
    run(async () => {
      const tok = await api.choirPickFolder()
      if (tok) {
        await api.choirSetFolder(m.choir_id, tok)
        await refresh()
        await sync()
      }
    })
  const joinFolder = () =>
    run(async () => {
      const m = await api.choirJoinFolder(fj.folder.trim(), fj.name.trim(), fj.part.trim())
      fj = { folder: '', name: '', part: '' }
      await refresh()
      await sync()
      msg = t('choir.joinedFolder', { choir: m.choir_name, code: m.fingerprint }) + ' ' + msg
    })

  // ----------------------------------------------------------- conductor
  let info: ConductorInfo | null = $state(null)
  let reg = $state({ server: 'https://', code: '', name: '', email: '' })
  let newChoir = $state('')
  let current = $state('')
  let roster: Roster | null = $state(null)
  let code: { code: string; seconds_left: number } | null = $state(null)
  let showCode = $state(false)
  let inv = $state({ name: '', part: '', email: '', method: 'password' as 'password' | 'code', password: '' })
  let made: { code: string; link: string; mailto: string; password: string | null; name: string } | null = $state(null)
  let folder = $state('')

  async function loadInfo() {
    info = await api.conductorInfo()
    if (reg.server === 'https://' && info.default_server) reg.server = info.default_server
    if (!myName) myName = info.name
    if (!current && info.choirs.length) current = info.choirs[0].choir_id
    folder = info.choirs.find((c) => c.choir_id === current)?.folder ?? ''
    // COND-09: the plan is read from the server; offline it stays unknown.
    if (info.registered) plan = await api.conductorPlan().catch(() => null)
  }

  type MyPlan = { email: string | null; plan: string | null; source: string; expires: number | null }
  let plan: MyPlan | null = $state(null)
  const DAY = 86400
  const planDays = $derived(plan?.expires == null ? null : Math.floor((plan.expires - Date.now() / 1000) / DAY))
  const planDate = (s: number) => new Date(s * 1000).toLocaleDateString(i18n.lang)
  // Renew adds a year to the plan of the connected email (simulated for now).
  const renew = () =>
    run(async () => {
      if (!info) return
      await api.conductorPurchase(info.server, plan?.email ?? info.email)
      plan = await api.conductorPlan()
      msg = plan.expires === null ? t('cond.planForever2') : t('cond.planRenewed', { date: planDate(plan.expires) })
    })
  if (isConductor()) loadInfo().catch((e) => (msg = String(e)))

  $effect(() => {
    if (!isConductor() || !current || !info?.registered) return
    roster = null
    if (info.choirs.find((c) => c.choir_id === current)?.local) return
    folder = info.choirs.find((c) => c.choir_id === current)?.folder ?? ''
    api
      .conductorRoster(current)
      .then((r) => (roster = r))
      .catch((e) => (msg = t('choir.failed', { e: String(e) })))
  })

  // The rehearsal code ticks while shown.
  $effect(() => {
    if (!showCode || !current) return
    let stop = false
    const tick = async () => {
      if (stop) return
      try {
        code = await api.conductorRehearsalCode(current)
      } catch (e) {
        msg = String(e)
      }
      setTimeout(tick, 1000)
    }
    tick()
    return () => (stop = true)
  })

  // COND-07: no server; choirs shared through a Dropbox/Drive folder.
  let myName = $state('')
  let local = $state({ name: '', folder: '' })
  let showServer = $state(false)
  const saveName = () =>
    run(async () => {
      info = await api.conductorSetName(myName.trim())
    })
  const createLocal = () =>
    run(async () => {
      if (!info?.name && myName.trim()) info = await api.conductorSetName(myName.trim())
      const c = await api.conductorCreateLocalChoir(local.name.trim(), local.folder.trim())
      local = { name: '', folder: '' }
      await loadInfo()
      current = c.choir_id
      msg = t('cond.localMade', { choir: c.name })
    })
  const cur = $derived(info?.choirs.find((c) => c.choir_id === current) ?? null)

  const register = () =>
    run(async () => {
      info = await api.conductorRegister(reg.server.trim(), reg.code.trim(), reg.name.trim(), reg.email.trim())
      plan = await api.conductorPlan().catch(() => null)
      msg = t('cond.registered')
    })

  // COND-09: buy a plan (simulated), then connect without a code.
  const purchase = () =>
    run(async () => {
      if (!reg.email.trim()) {
        msg = t('cond.planNeedsEmail')
        return
      }
      const p = await api.conductorPurchase(reg.server.trim(), reg.email.trim())
      msg = p.expires === null ? t('cond.planForever') : t('cond.planUntil', { date: new Date(p.expires * 1000).toLocaleDateString(i18n.lang) })
    })

  const createChoir = () =>
    run(async () => {
      if (!newChoir.trim()) return
      const c = await api.conductorCreateChoir(newChoir.trim())
      newChoir = ''
      await loadInfo()
      current = c.choir_id
    })

  const suggest = () =>
    run(async () => {
      inv.password = await api.conductorSuggestPassword()
    })

  const invite = () =>
    run(async () => {
      if (!inv.name.trim() || !inv.email.trim()) {
        msg = t('cond.needNameEmail')
        return
      }
      if (inv.method === 'password' && !inv.password.trim()) inv.password = await api.conductorSuggestPassword()
      const r = await api.conductorInvite(
        current,
        inv.name.trim(),
        inv.part.trim(),
        inv.email.trim(),
        inv.method,
        inv.method === 'password' ? inv.password.trim() : null,
        i18n.lang === 'sv',
      )
      made = { code: r.code, link: r.link, mailto: r.mailto, password: inv.method === 'password' ? inv.password.trim() : null, name: inv.name.trim() }
      inv = { name: '', part: '', email: '', method: inv.method, password: '' }
      roster = await api.conductorRoster(current)
    })

  const openMail = () =>
    run(async () => {
      if (made) await invoke('conductor_open_mail', { url: made.mailto })
    })

  async function copy(text: string) {
    try {
      await navigator.clipboard.writeText(text)
      msg = t('cond.copied')
    } catch {
      msg = text
    }
  }

  const revoke = (id: string, name: string) =>
    run(async () => {
      if (!(await confirmBox(t('cond.revokeAsk', { name })))) return
      await api.conductorRevoke(current, id)
      roster = await api.conductorRoster(current)
    })

  const dropInvite = (id: string) =>
    run(async () => {
      await api.conductorDeleteInvite(current, id)
      roster = await api.conductorRoster(current)
    })

  const saveFolder = () =>
    run(async () => {
      await api.conductorSetFolder(current, folder.trim() || null)
      await loadInfo()
      msg = folder.trim() ? t('cond.folderSet') : t('cond.folderOff')
    })
</script>

<div class="sheetbg" role="presentation" onclick={onclose}></div>
<div class="choir glass" role="dialog" aria-label={t('choir.title')}>
  <h3>{isConductor() ? t('cond.title') : t('choir.title')}</h3>

  {#if isConductor()}
    {#if info}
      {#if info.choirs.length || info.registered}
        <p class="hint">
          {info.registered ? t('cond.signedIn', { name: info.name, server: info.server }) : t('cond.noServer', { name: info.name })}
        </p>
        <div class="row">
          {#if info.choirs.length}
            <label
              >{t('cond.choir')}
              <select bind:value={current} aria-label={t('cond.choir')}>
                {#each info.choirs as c (c.choir_id)}<option value={c.choir_id}>{c.local ? t('cond.choirFolder', { name: c.name }) : c.name}</option>{/each}
              </select>
            </label>
          {/if}
          {#if info.registered}
            <input bind:value={newChoir} placeholder={t('cond.newChoirPh')} aria-label={t('cond.newChoir')} />
            <button disabled={busy || !newChoir.trim()} onclick={createChoir}>{t('cond.newChoir')}</button>
          {/if}
        </div>
        <!-- A folder choir has no invitations; say how to get them. -->
        {#if info.registered && (!cur || cur.local)}
          <p class="hint" role="note">{t('cond.serverChoirHint')}</p>
        {/if}
      {:else}
        <p>{t('cond.startIntro')}</p>
        <label>{t('cond.name')} <input bind:value={myName} autocomplete="name" onblur={() => myName.trim() && myName.trim() !== info?.name && saveName()} /></label>
      {/if}

      <details open={!info.choirs.length}>
        <summary>{t('cond.localTitle')}</summary>
        <p class="hint">{t('cond.localIntro')}</p>
        <div class="grid">
          <label>{t('cond.choirName')} <input bind:value={local.name} /></label>
          <label>{t('cond.folder')} <input bind:value={local.folder} placeholder="~/Dropbox/Kören" class="wide" /></label>
        </div>
        <div class="row">
          <button class="primary" disabled={busy || !local.name.trim() || !local.folder.trim() || !(info.name || myName.trim())} onclick={createLocal}
            >{t('cond.localCreate')}</button
          >
        </div>
      </details>

      {#if info.registered && plan}
        <section class="plan" aria-labelledby="plan-h">
          <h4 id="plan-h">{t('cond.planTitle')}</h4>
          {#if plan.plan === null}
            <p class="hint">{t('cond.planByCode')}</p>
          {:else if plan.expires === null}
            <p>{t('cond.planNoEnd')}</p>
          {:else if planDays !== null && planDays < 0}
            <p role="alert">{t('cond.planExpired', { date: planDate(plan.expires) })}</p>
          {:else}
            <p role={planDays !== null && planDays <= 30 ? 'alert' : undefined}>
              {t(planDays !== null && planDays <= 30 ? 'cond.planEndsSoon' : 'cond.planEnds', { date: planDate(plan.expires), days: String(planDays) })}
            </p>
          {/if}
          {#if plan.plan !== null && plan.expires !== null}
            <div class="row"><button disabled={busy} onclick={renew}>{t('cond.planRenew')}</button></div>
            <p class="hint">{t('cond.planTestNote')}</p>
          {/if}
        </section>
      {/if}

      {#if !info.registered}
        <details bind:open={showServer}>
          <summary>{t('cond.serverTitle')}</summary>
          <p class="hint">{t('cond.registerIntro')}</p>
          <label>{t('cond.server')} <input bind:value={reg.server} autocomplete="url" /></label>
          <label>{t('cond.code')} <input bind:value={reg.code} type="password" autocomplete="off" /></label>
          <label>{t('cond.name')} <input bind:value={reg.name} autocomplete="name" /></label>
          <label>{t('cond.email')} <input bind:value={reg.email} type="email" autocomplete="email" /></label>
          <div class="row">
            <button class="primary" disabled={busy} onclick={register}>{t('cond.register')}</button>
            <button disabled={busy} onclick={purchase}>{t('cond.buy')}</button>
          </div>
        </details>
      {/if}

      {#if cur?.local}
        <h4>{t('cond.localJoinTitle')}</h4>
        <p class="hint">{t('cond.localJoinHint', { folder: cur.folder ?? '' })}</p>
        <p class="fp">{t('cond.checkCode')} <b class="pw">{info.fingerprint}</b></p>
        <h4>{t('cond.folder')}</h4>
        <div class="row">
          <input bind:value={folder} aria-label={t('cond.folder')} class="wide" />
          <button onclick={saveFolder} disabled={busy || !folder.trim()}>{t('common.save')}</button>
        </div>
      {/if}
      {#if current && cur && !cur.local}
        <h4>{t('cond.codeTitle')}</h4>
        <p class="hint">{t('cond.codeHint')}</p>
        <div class="row">
          <button aria-pressed={showCode} onclick={() => (showCode = !showCode)}>{showCode ? t('cond.hideCode') : t('cond.showCode')}</button>
        </div>
        {#if showCode && code}
          <p class="bigcode" aria-live="polite" aria-label={t('cond.codeNow', { code: code.code.split('').join(' ') })}>
            {code.code.slice(0, 3)}&nbsp;{code.code.slice(3)}
          </p>
          <p class="hint">{t('cond.codeLeft', { n: code.seconds_left })}</p>
        {/if}

        <h4>{t('cond.invite')}</h4>
        <div class="grid">
          <label>{t('cond.memberName')} <input bind:value={inv.name} /></label>
          <label>{t('cond.part')} <input bind:value={inv.part} placeholder="Alt 1" /></label>
          <label>{t('cond.email')} <input bind:value={inv.email} type="email" /></label>
          <fieldset>
            <legend>{t('cond.factor')}</legend>
            <label><input type="radio" bind:group={inv.method} value="password" /> {t('cond.byPassword')}</label>
            <label><input type="radio" bind:group={inv.method} value="code" /> {t('cond.byCode')}</label>
          </fieldset>
          {#if inv.method === 'password'}
            <label
              >{t('cond.password')} <input bind:value={inv.password} autocomplete="off" />
              <button onclick={suggest} disabled={busy}>{t('cond.suggest')}</button></label
            >
          {/if}
        </div>
        <div class="row"><button class="primary" disabled={busy} onclick={invite}>{t('cond.makeInvite')}</button></div>
        {#if made}
          <div class="made glass" role="status">
            <p>{t('cond.inviteMade', { name: made.name })}</p>
            <p>{t('cond.inviteCode')} <b class="pw">{made.code}</b></p>
            {#if made.password}<p>{t('cond.tellPassword')} <b class="pw">{made.password}</b></p>{/if}
            <div class="row">
              <button onclick={openMail}>{t('cond.openMail')}</button>
              <button onclick={() => copy(made!.link)}>{t('cond.copyLink')}</button>
            </div>
          </div>
        {/if}

        <h4>{t('cond.members')}</h4>
        {#if roster}
          {#if roster.members.length}
            <ul class="people">
              {#each roster.members as m (m.member_id)}
                <li>
                  <span><b>{m.name}</b> · {m.part || '–'} · {m.device_name}{m.revoked ? ` · ${t('cond.revoked')}` : ''}</span>
                  {#if !m.revoked}<button onclick={() => revoke(m.member_id, m.name)} aria-label={t('cond.revokeOne', { name: m.name })}
                      >{t('cond.revoke')}</button
                    >{/if}
                </li>
              {/each}
            </ul>
          {:else}<p class="hint">{t('cond.noMembers')}</p>{/if}
          {#if roster.invites.some((i) => !i.used)}
            <h4>{t('cond.pending')}</h4>
            <ul class="people">
              {#each roster.invites.filter((i) => !i.used) as i (i.invite_id)}
                <li>
                  <span>{i.name} · {i.email} · {i.method === 'code' ? t('cond.byCode') : t('cond.byPassword')}{i.locked ? ` · ${t('cond.locked')}` : ''}</span>
                  <button onclick={() => dropInvite(i.invite_id)} aria-label={t('cond.dropInvite', { name: i.name })}>{t('common.delete')}</button>
                </li>
              {/each}
            </ul>
          {/if}
        {/if}

        <h4>{t('cond.folder')}</h4>
        <p class="hint">{t('cond.folderHint')}</p>
        <div class="row">
          <input bind:value={folder} placeholder="~/Dropbox/Kören" aria-label={t('cond.folder')} class="wide" />
          <button onclick={saveFolder} disabled={busy}>{t('common.save')}</button>
        </div>
      {/if}
    {/if}
  {:else}
    <p class="hint">{t('choir.intro', { app: appName() })}</p>
    {#each memberships as m (m.choir_id)}
      <div class="member glass">
        <p><b>{m.choir_name}</b> · {t('choir.conductor', { name: m.conductor_name })}</p>
        <p class="hint">{t('choir.you', { name: m.name, part: m.part || '–' })}</p>
        {#if m.folder}<p class="hint">{t('choir.folder', { folder: m.folder })}</p>{/if}
        <p class="hint">{t('cond.checkCode')} <b>{m.fingerprint}</b></p>
        <div class="row">
          {#if touchOS}
            <button onclick={() => pickMemberFolder(m)} disabled={busy}>{t('choir.chooseFolder')}</button>
            {#if m.server && m.folder}<button onclick={() => setMemberFolder(m)} disabled={busy}>{t('choir.folderOff')}</button>{/if}
          {:else if m.server && !android}
            <!-- Android has no folder picker yet and cannot read Drive by path: the server brings the sets. -->
            <input bind:value={folderInput[m.choir_id]} placeholder={t('choir.folderPh')} aria-label={t('choir.folderLabel')} />
            <button onclick={() => setMemberFolder(m)} disabled={busy}>{m.folder ? t('choir.folderOff') : t('choir.folderOn')}</button>
          {/if}
          <button onclick={() => leave(m)} disabled={busy}>{t('choir.leave')}</button>
        </div>
      </div>
    {/each}
    {#if memberships.length}
      <div class="row"><button class="primary" disabled={busy} onclick={() => run(sync)}>{t('choir.syncNow')}</button></div>
    {/if}
    <h4>{t('choir.join')}</h4>
    <label class="col"
      >{t('choir.link')}
      <input bind:value={link} placeholder="KQ7M-2XPA" autocapitalize="characters" autocomplete="off" spellcheck="false" />
    </label>
    <label>{t('choir.secret')} <input bind:value={secret} autocomplete="one-time-code" /></label>
    <p class="hint">{t('choir.secretHint')}</p>
    <div class="row"><button class="primary" disabled={busy || !link.trim() || !secret.trim()} onclick={join}>{t('choir.joinBtn')}</button></div>
    {#if !android}
    <details>
      <summary>{t('choir.folderJoinTitle')}</summary>
      <p class="hint">{t('choir.folderJoinHint')}</p>
      <div class="grid">
        {#if touchOS}
          <div class="row">
            <button onclick={pickFolder} disabled={busy}>{t('choir.chooseFolder')}</button>
            {#if fjLabel}<span class="hint">{fjLabel}</span>{/if}
          </div>
        {:else}
          <label>{t('choir.folderLabel')} <input bind:value={fj.folder} placeholder={t('choir.folderPh')} class="wide" /></label>
        {/if}
        <label>{t('cond.memberName')} <input bind:value={fj.name} autocomplete="name" /></label>
        <label>{t('cond.part')} <input bind:value={fj.part} placeholder="Alt 1" /></label>
      </div>
      <div class="row">
        <button class="primary" disabled={busy || !fj.folder.trim() || !fj.name.trim()} onclick={joinFolder}>{t('choir.folderJoinBtn')}</button>
      </div>
    </details>
    {/if}
  {/if}

  {#if msg}<p role="status" class="msg">{msg}</p>{/if}
  <button class="close" onclick={onclose}>{t('common.close')}</button>
</div>

<style>
  .sheetbg {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.25);
    z-index: 40;
  }
  .choir {
    position: fixed;
    z-index: 41;
    left: 50%;
    top: 50%;
    transform: translate(-50%, -50%);
    width: min(40rem, 92vw);
    max-height: 88vh;
    overflow: auto;
    padding: 1.25rem 1.375rem;
    border-radius: 1.125rem;
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }
  h3,
  h4 {
    margin: 0.25rem 0 0;
  }
  p {
    margin: 0;
  }
  label {
    display: flex;
    gap: 0.5rem;
    align-items: center;
    flex-wrap: wrap;
  }
  label.col {
    flex-direction: column;
    align-items: stretch;
  }
  input,
  select,
  textarea {
    font: inherit;
  }
  .wide {
    flex: 1;
    min-width: 12rem;
  }
  .row {
    display: flex;
    gap: 0.5rem;
    flex-wrap: wrap;
    align-items: center;
  }
  .grid {
    display: flex;
    flex-direction: column;
    gap: 0.375rem;
  }
  fieldset {
    border: none;
    padding: 0;
    margin: 0;
    display: flex;
    gap: 1rem;
    flex-wrap: wrap;
  }
  legend {
    padding: 0;
    margin-bottom: 0.25rem;
  }
  .hint {
    font-size: 0.8125rem;
    color: var(--ink-muted);
  }
  details {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }
  summary {
    cursor: pointer;
    font-weight: 600;
    min-height: 2.75rem;
    display: flex;
    align-items: center;
  }
  .fp {
    font-size: 1.125rem;
  }
  .bigcode {
    font-size: 4rem;
    font-weight: 700;
    letter-spacing: 0.1em;
    font-variant-numeric: tabular-nums;
    color: var(--accent);
  }
  .made,
  .member {
    padding: 0.625rem 0.75rem;
    border-radius: 0.75rem;
    display: flex;
    flex-direction: column;
    gap: 0.375rem;
  }
  .pw {
    font-family: ui-monospace, monospace;
  }
  .people {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
  }
  .people li {
    display: flex;
    gap: 0.5rem;
    align-items: center;
    justify-content: space-between;
  }
  .msg {
    font-size: 0.875rem;
  }
  button.primary {
    background: var(--accent);
    color: var(--accent-ink);
  }
  .close {
    align-self: flex-end;
  }
</style>
