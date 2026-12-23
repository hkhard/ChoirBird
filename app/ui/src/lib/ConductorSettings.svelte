<script lang="ts">
  // COND-12: ConductorBird's Settings window, laid out like the system's own
  // settings: a searchable sidebar of panes on the left, grouped rows on the
  // right, and changes take effect at once (no Save button).
  // Panes: General (name, language, appearance, check code), Account (server
  // connection and conductor plan, COND-04/09), Choirs (choirs through
  // ChoirBird, and folder choirs with their own shared folders, COND-04/07),
  // Library on your computers (the private library sync folder, COND-19;
  // kept apart from the choirs' folders so the two are never mixed up),
  // Rehearsal code (interval and QR join, COND-10/11).
  import { api, type ConductorDevice, type ConductorInfo, type ConductorSeats, type ConductorSettings } from './api'
  import Appearance from './Appearance.svelte'
  import { t, i18n, setLang } from './i18n.svelte'
  import { folderText } from './folderError'
  import { ask, choose, confirmBox } from './prompts.svelte'

  export type Pane = 'general' | 'account' | 'choirs' | 'library' | 'code'
  let {
    onclose,
    pane: start = 'general',
    signinLink = '',
    onsynced,
  }: { onclose: () => void; pane?: Pane; signinLink?: string; onsynced?: () => void | Promise<void> } = $props()

  // COND-19: the same library (scores, setlists, notes) on every computer
  // the conductor uses: DATA-02 sync through a shared folder.
  let syncName: string | null = $state(null)
  api.syncFolderName().then((n) => (syncName = n)).catch(() => {})
  const syncNow = () =>
    run(async () => {
      try {
        const r = await api.syncNow()
        msg = t('sync.done', { sent: r.sent, received: r.received })
        if (r.changed) await onsynced?.()
      } catch (e) {
        msg = folderText(e) ?? t('backup.failed', { e: String(e) })
      }
    })
  const chooseSync = async () => {
    try {
      const n = await api.chooseSyncFolder()
      if (n) {
        syncName = n
        await syncNow()
      }
    } catch (e) {
      msg = folderText(e) ?? t('backup.failed', { e: String(e) })
    }
  }
  // COND-19: folder choirs (no server) move with a one-time code.
  const copyTransfer = () =>
    run(async () => {
      try {
        await navigator.clipboard.writeText(await api.conductorTransferCode())
        msg = t('cfg.transferCopied')
      } catch (e) {
        msg = t('choir.failed', { e: String(e) })
      }
    })
  const takeTransfer = async () => {
    const code = await ask(t('cfg.transferAsk'))
    if (!code) return
    await run(async () => {
      try {
        msg = t('cfg.transferTaken', { n: String(await api.conductorTakeTransfer(code)) })
        info = await api.conductorInfo()
      } catch (e) {
        msg = t('choir.failed', { e: String(e) })
      }
    })
  }
  const stopSync = () =>
    run(async () => {
      await api.forgetSyncFolder()
      syncName = null
    })

  // svelte-ignore state_referenced_locally
  let pane: Pane = $state(start)
  let search = $state('')
  let msg = $state('')
  let busy = $state(false)
  let info: ConductorInfo | null = $state(null)
  let settings: ConductorSettings | null = $state(null)
  let name = $state('')

  async function run(f: () => Promise<void>) {
    busy = true
    msg = ''
    try {
      await f()
    } catch (e) {
      msg = folderText(e) ?? t('choir.failed', { e: String(e) })
    }
    busy = false
  }

  async function load() {
    info = await api.conductorInfo()
    settings = await api.conductorSettings()
    name = info.name
    if (reg.server === 'https://' && info.default_server) reg.server = info.default_server
    if (!reg.name) reg.name = info.name
    plan = info.registered ? await api.conductorPlan().catch(() => null) : null
    await loadAccount()
  }
  // COND-16: Devices and score admins of the signed-in account.
  let devices: ConductorDevice[] = $state([])
  let seats: ConductorSeats | null = $state(null)
  async function loadAccount() {
    devices = info?.registered ? await api.conductorDevices().catch(() => []) : []
    seats = info?.registered ? await api.conductorSeats().catch(() => null) : null
  }
  // COND-16: a conductorbird://signin link (mail or thank-you page) signs in at once.
  // svelte-ignore state_referenced_locally
  const startLink = signinLink
  load()
    .then(async () => {
      if (!startLink) return
      pane = 'account'
      await run(async () => {
        msg = t('acct.signingIn')
        if (info?.registered) {
          if (!(await confirmBox(t('acct.switchAsk')))) {
            msg = ''
            return
          }
          await api.conductorSignOut()
        }
        info = await api.conductorSignInLink(startLink)
        await load()
        msg = t('acct.signedIn', { email: info?.email ?? '' })
      })
    })
    .catch((e) => (msg = String(e)))

  const panes: { id: Pane; icon: string; words: string }[] = [
    { id: 'general', icon: '⚙︎', words: 'name language appearance theme check code namn språk utseende tema kontrollkod' },
    { id: 'account', icon: '☁︎', words: 'server account plan buy renew email konto köp förnya e-post anslut connect' },
    { id: 'choirs', icon: '♫', words: 'choir choirs folder choirs dropbox drive transfer kör körer mappkörer flytta' },
    { id: 'library', icon: '⇄', words: 'library sync folder computers onedrive icloud bibliotek synka mapp datorer' },
    { id: 'code', icon: '⏱︎', words: 'rehearsal code qr interval seconds minutes join övningskod intervall sekunder minuter gå med' },
  ]
  const paneName = (p: Pane) => t(`cfg.pane.${p}` as Parameters<typeof t>[0])
  const shown = $derived(
    panes.filter((p) => {
      const q = search.trim().toLowerCase()
      return !q || paneName(p.id).toLowerCase().includes(q) || p.words.includes(q)
    }),
  )

  // ------------------------------------------------------------- general
  const saveName = () =>
    run(async () => {
      if (!name.trim() || name.trim() === info?.name) return
      info = await api.conductorSetName(name.trim())
      msg = t('cfg.saved')
    })

  // ------------------------------------------------------------- account
  let reg = $state({ server: 'https://', code: '', name: '', email: '' })
  // COND-16: sign in by email: a link and a 6-digit code by mail.
  let signin = $state({ email: '', code: '', sent: false })
  let adminEmail = $state('')
  const isOwner = $derived((info as ConductorInfo | null)?.role !== 'admin')
  const seatsFull = (e: unknown) => String(e).includes('(409)')
  const sendLink = () =>
    run(async () => {
      const email = signin.email.trim()
      if (!email) return
      await api.conductorSignInStart(reg.server.trim(), email, i18n.lang)
      signin.sent = true
      msg = t('acct.sent', { email })
    })
  const signInCode = () =>
    run(async () => {
      try {
        info = await api.conductorSignInCode(reg.server.trim(), signin.email.trim(), signin.code.trim())
      } catch (e) {
        msg = seatsFull(e) ? t('acct.seatsFull') : t('choir.failed', { e: String(e) })
        return
      }
      signin = { email: '', code: '', sent: false }
      await load()
      msg = t('acct.signedIn', { email: info?.email ?? '' })
    })
  const signOut = (switching: boolean) =>
    run(async () => {
      if (!(await confirmBox(t(switching ? 'acct.switchAsk' : 'acct.signOutAsk')))) return
      const told = await api.conductorSignOut()
      await load()
      msg = told ? t('acct.signedOut') : t('acct.signedOutOffline')
      if (switching) document.querySelector<HTMLInputElement>('.settings input[autocomplete="email"]')?.focus()
    })
  const revoke = (d: ConductorDevice) =>
    run(async () => {
      if (!(await confirmBox(t('acct.revokeAsk', { name: d.name })))) return
      await api.conductorRevokeDevice(d.device_id)
      await loadAccount()
      msg = t('acct.revoked', { name: d.name })
    })
  const addAdmin = () =>
    run(async () => {
      const email = adminEmail.trim()
      if (!email) return
      try {
        seats = await api.conductorAddAdmin(email)
      } catch (e) {
        msg = seatsFull(e) ? t('acct.seatsFull') : t('choir.failed', { e: String(e) })
        return
      }
      adminEmail = ''
      msg = t('acct.adminAdded', { email })
    })
  const removeAdmin = (email: string) =>
    run(async () => {
      if (!(await confirmBox(t('acct.removeAdminAsk', { email })))) return
      seats = await api.conductorRemoveAdmin(email)
      await loadAccount()
      msg = t('acct.adminRemoved', { email })
    })
  type MyPlan = Awaited<ReturnType<typeof api.conductorPlan>>
  let plan: MyPlan | null = $state(null)
  const planDays = $derived(plan?.expires == null ? null : Math.floor((plan.expires - Date.now() / 1000) / 86400))
  const planDate = (s: number) => new Date(s * 1000).toLocaleDateString(i18n.lang)
  const register = () =>
    run(async () => {
      info = await api.conductorRegister(reg.server.trim(), reg.code.trim(), reg.name.trim(), reg.email.trim())
      plan = await api.conductorPlan().catch(() => null)
      msg = t('cond.registered')
    })
  // COND-14: the test purchase before connecting is gone; a new email gets
  // a 90-day trial instead.
  const renew = () =>
    run(async () => {
      if (!info) return
      await api.conductorPurchase(info.server, plan?.email ?? info.email)
      plan = await api.conductorPlan()
      msg = plan.expires === null ? t('cond.planForever2') : t('cond.planRenewed', { date: planDate(plan.expires) })
    })
  // COND-15: Stripe Managed Payments subscriptions, bought in the browser.
  const PRICES = { monthly: 9.95, yearly: 95 } as const
  const price = (p: 'monthly' | 'yearly') =>
    new Intl.NumberFormat(i18n.lang, {
      style: 'currency',
      currency: 'EUR',
      minimumFractionDigits: Number.isInteger(PRICES[p]) ? 0 : 2,
    }).format(PRICES[p])
  const subscribed = $derived(
    plan?.source === 'stripe' && ['active', 'trialing', 'past_due'].includes(plan.status ?? ''),
  )
  const subscribe = (p: 'monthly' | 'yearly') =>
    run(async () => {
      if (!info) return
      try {
        await api.openUrl(await api.conductorCheckout(p, plan?.email ?? info.email))
        msg = t('cond.subOpened')
      } catch (e) {
        msg = String(e).includes('(503)') ? t('cond.subNotReady') : t('choir.failed', { e: String(e) })
      }
    })
  const manage = () =>
    run(async () => {
      try {
        await api.openUrl(await api.conductorBillingPortal())
        msg = t('cond.subPortalOpened')
      } catch (e) {
        msg = String(e).includes('(404)') ? t('cond.subNoPortal') : t('choir.failed', { e: String(e) })
      }
    })
  // COND-17: inside the 30-day grace the one-time offer comes first
  // (25% back and stay); cancelling there ends the plan with a refund.
  const cancelSub = () =>
    run(async () => {
      if (!plan) return
      let choice: 'offer' | 'cancel' = 'cancel'
      if (plan.offer) {
        const i = await choose(t('cond.cancelOfferAsk'), [{ label: t('cond.cancelKeep') }, { label: t('cond.cancelRefund'), danger: true }])
        if (i === null) return
        if (i === 0) choice = 'offer'
      } else if (!(await confirmBox(plan.grace_until ? t('cond.cancelGraceAsk') : t('cond.cancelAsk', { date: planDate(plan.expires) })))) return
      try {
        const r = await api.conductorCancel(choice)
        msg = r.kept ? t('cond.cancelKept') : r.ended ? t('cond.cancelEnded') : t('cond.cancelEnds', { date: planDate(r.ends ?? plan.expires) })
      } catch (e) {
        msg = t('choir.failed', { e: String(e) })
      }
      plan = await api.conductorPlan()
    })
  const refresh = () =>
    run(async () => {
      plan = await api.conductorPlan()
      msg = t('cond.planRefreshed')
    })

  // -------------------------------------------------------------- choirs
  let newChoir = $state('')
  let local = $state({ name: '', folder: '' })
  let folders: Record<string, string> = $state({})
  $effect(() => {
    for (const c of info?.choirs ?? []) if (!(c.choir_id in folders)) folders[c.choir_id] = c.folder ?? ''
  })
  const createChoir = () =>
    run(async () => {
      if (!newChoir.trim()) return
      const c = await api.conductorCreateChoir(newChoir.trim())
      newChoir = ''
      await load()
      msg = t('cfg.choirMade', { choir: c.name })
    })
  // COND-23: the member register's usual groups (board, committees ...)
  // for a choir; the register itself offers this only until it has groups.
  const usualGroups = (choir: string, name: string) =>
    run(async () => {
      if (!(await confirmBox(t('cfg.usualGroupsAsk', { choir: name })))) return
      const added = await api.registerAddSuggestedGroups(choir, i18n.lang)
      msg = added.length ? t('cfg.usualGroupsMade', { n: added.length, choir: name, list: added.map((g) => g.name).join(', ') }) : t('cfg.usualGroupsNone', { choir: name })
    })
  const createLocal = () =>
    run(async () => {
      if (!info?.name && name.trim()) info = await api.conductorSetName(name.trim())
      const c = await api.conductorCreateLocalChoir(local.name.trim(), local.folder.trim())
      local = { name: '', folder: '' }
      await load()
      msg = t('cond.localMade', { choir: c.name })
    })
  // COND-13: delete a choir (server: with its members, invitations and sets).
  const deleteChoir = (id: string, choir: string, local: boolean) =>
    run(async () => {
      const ask = local ? t('cfg.deleteFolderAsk', { choir }) : t('cfg.deleteServerAsk', { choir })
      if (!(await confirmBox(ask))) return
      info = await api.conductorDeleteChoir(id)
      delete folders[id]
      msg = t('cfg.deleted', { choir })
    })
  // COND-19: the system folder dialog instead of typing a path.
  const browseFolder = async (id: string | null) => {
    try {
      const f = await api.choirPickFolder()
      if (!f) return
      if (id === null) local.folder = f
      else {
        folders[id] = f
        saveFolder(id)
      }
    } catch (e) {
      msg = t('choir.failed', { e: String(e) })
    }
  }
  const serverChoirs = $derived((info as ConductorInfo | null)?.choirs.filter((c) => !c.local) ?? [])
  const folderChoirs = $derived((info as ConductorInfo | null)?.choirs.filter((c) => c.local) ?? [])
  const saveFolder = (id: string) =>
    run(async () => {
      const f = (folders[id] ?? '').trim()
      await api.conductorSetFolder(id, f || null)
      await load()
      msg = f ? t('cond.folderSet') : t('cond.folderOff')
    })

  // ------------------------------------------------------ rehearsal code
  const STEPS = [30, 60, 180] as const
  const stepName = (s: number) => (s === 30 ? t('cfg.step30') : s === 60 ? t('cfg.step60') : t('cfg.step180'))
  // COND-21: what deleting a published setlist does.
  const ON_DELETE = [
    ['ask', 'cfg.onDeleteAsk'],
    ['remove', 'cfg.onDeleteRemove'],
    ['keep', 'cfg.onDeleteKeep'],
  ] as const

  // COND-22: the note editor's keys.
  const KEYMAPS = ['musescore', 'sibelius', 'dorico', 'finale'] as const

  const saveSettings = (patch: Partial<ConductorSettings>) =>
    run(async () => {
      if (!settings) return
      settings = await api.conductorSaveSettings({ ...settings, ...patch })
      msg = t('cfg.saved')
    })

  function key(e: KeyboardEvent) {
    if (e.key === 'Escape') onclose()
  }
</script>

<div class="sheetbg" role="presentation" onclick={onclose}></div>
<div class="settings glass" role="dialog" aria-modal="true" aria-labelledby="settings-h" tabindex="-1" onkeydown={key}>
  <nav class="side" aria-label={t('cfg.title')}>
    <h2 id="settings-h">{t('cfg.title')}</h2>
    <input class="search" type="search" bind:value={search} placeholder={t('cfg.search')} aria-label={t('cfg.search')} />
    <ul>
      {#each shown as p (p.id)}
        <li>
          <button class:on={pane === p.id} aria-current={pane === p.id ? 'page' : undefined} onclick={() => (pane = p.id)}
            ><span class="ico" aria-hidden="true">{p.icon}</span>{paneName(p.id)}</button
          >
        </li>
      {/each}
    </ul>
  </nav>

  <section class="pane" aria-labelledby="pane-h">
    <header>
      <h3 id="pane-h">{paneName(pane)}</h3>
      <button class="close" onclick={onclose}>{t('common.close')}</button>
    </header>

    {#if !info || !settings}
      <p class="hint">…</p>
    {:else if pane === 'general'}
      <div class="group">
        <label class="item"
          ><span>{t('cond.name')}</span>
          <input bind:value={name} autocomplete="name" onchange={saveName} /></label
        >
        <label class="item"
          ><span>{t('about.language')}</span>
          <select value={i18n.lang} onchange={(e) => setLang((e.target as HTMLSelectElement).value as 'sv' | 'en')}>
            <option value="sv">{t('lang.sv')}</option>
            <option value="en">{t('lang.en')}</option>
          </select></label
        >
        <div class="item"><span id="appearance-l">{t('read.appearance')}</span><Appearance /></div>
      </div>
      <div class="group">
        <div class="item"><span>{t('cond.checkCode')}</span><b class="mono">{info.fingerprint}</b></div>
      </div>
      <p class="foot">{t('cfg.checkCodeHint')}</p>
      {#if settings}
        <div class="group">
          <div class="item">
            <span id="ondel-l">{t('cfg.onDelete')}</span>
            <div class="segmented" role="radiogroup" aria-labelledby="ondel-l">
              {#each ON_DELETE as [v, label] (v)}
                <button role="radio" aria-checked={settings.on_delete === v} class:on={settings.on_delete === v} disabled={busy} onclick={() => saveSettings({ on_delete: v })}
                  >{t(label)}</button
                >
              {/each}
            </div>
          </div>
        </div>
        <p class="foot">{t('cfg.onDeleteHint')}</p>
        <div class="group">
          <div class="item">
            <span id="keymap-l">{t('cfg.keymap')}</span>
            <div class="segmented" role="radiogroup" aria-labelledby="keymap-l">
              {#each KEYMAPS as v (v)}
                <button role="radio" aria-checked={(settings.keymap ?? 'musescore') === v} class:on={(settings.keymap ?? 'musescore') === v} disabled={busy} onclick={() => saveSettings({ keymap: v })}
                  >{t(`cfg.keymap.${v}`)}</button
                >
              {/each}
            </div>
          </div>
        </div>
        <p class="foot">{t('cfg.keymapHint')}</p>
      {/if}
    {:else if pane === 'account'}
      {#if info.registered}
        <div class="group">
          <div class="item"><span>{t('acct.signedInAs')}</span><span class="val">{info.email}</span></div>
          {#if info.role === 'admin'}
            <div class="item"><span></span><span class="hint">{t('acct.adminOf', { owner: info.account_email })}</span></div>
          {/if}
          <div class="item"><span>{t('cond.server')}</span><span class="val">{info.server}</span></div>
          <div class="item"><span>{t('cond.name')}</span><span class="val">{info.name}</span></div>
          <div class="item">
            <span></span>
            <span class="subbtns">
              <button disabled={busy} onclick={() => signOut(true)}>{t('acct.switch')}</button>
              <button class="danger" disabled={busy} onclick={() => signOut(false)}>{t('acct.signOut')}</button>
            </span>
          </div>
        </div>
        <h4>{t('cond.planTitle')}</h4>
        <div class="group plan">
          <div class="item">
            {#if !plan}
              <span class="hint">{t('cfg.planUnknown')}</span>
            {:else if plan.plan === null}
              <span>{t('cond.planByCode')}</span>
            {:else if plan.expires === null}
              <span>{t('cond.planNoEnd')}</span>
            {:else if planDays !== null && planDays < 0}
              <span role="alert">{t('cond.planExpired', { date: planDate(plan.expires) })}</span>
            {:else if plan.source === 'trial'}
              <span role={planDays !== null && planDays <= 14 ? 'alert' : undefined}
                >{t('cond.trialLeft', { days: String(planDays), date: planDate(plan.expires) })}</span
              >
            {:else if plan.source === 'stripe'}
              <span role={plan.status === 'past_due' ? 'alert' : undefined}
                >{plan.period === 'yearly' ? t('cond.subYearly') : plan.period === 'monthly' ? t('cond.subMonthly') : t('cond.planTitle')}.
                {t(plan.cancel_at_period_end || plan.status === 'canceled' ? 'cond.subEnds' : 'cond.subRenews', { date: planDate(plan.expires) })}
                {#if plan.status === 'past_due'}{t('cond.subPastDue')}{/if}</span
              >
            {:else}
              <span role={planDays !== null && planDays <= 30 ? 'alert' : undefined}
                >{t(planDays !== null && planDays <= 30 ? 'cond.planEndsSoon' : 'cond.planEnds', { date: planDate(plan.expires), days: String(planDays) })}</span
              >
            {/if}
          </div>
          {#if plan && plan.plan !== null && plan.expires !== null && !subscribed}
            <div class="item subs">
              <span>{t('cond.subPick')}</span>
              <span class="subbtns">
                <button disabled={busy} onclick={() => subscribe('monthly')}>{t('cond.subMonthlyBtn', { price: price('monthly') })}</button>
                <button disabled={busy} onclick={() => subscribe('yearly')}>{t('cond.subYearlyBtn', { price: price('yearly') })}</button>
              </span>
            </div>
          {/if}
          {#if plan?.manage}
            <div class="item"><span></span><button disabled={busy} onclick={manage}>{t('cond.subManage')}</button></div>
          {/if}
          {#if subscribed && (!plan?.cancel_at_period_end || plan?.grace_until)}
            <div class="item"><span></span><button disabled={busy} onclick={cancelSub}>{t('cond.subCancel')}</button></div>
          {/if}
          {#if plan?.simulation && plan.plan !== null && plan.expires !== null}
            <div class="item"><span></span><button disabled={busy} onclick={renew}>{t('cond.planRenew')}</button></div>
          {/if}
          <div class="item"><span></span><button disabled={busy} onclick={refresh}>{t('cond.planRefresh')}</button></div>
        </div>
        {#if plan && plan.plan !== null && plan.expires !== null && !subscribed}<p class="foot">{t('cond.subNote')}</p>{/if}
        <h4>{t('acct.devices')}</h4>
        <div class="group devices">
          {#each devices as d (d.device_id)}
            <div class="item">
              <span>{d.name} <span class="hint">{d.current ? t('acct.thisMac') : d.email}</span></span>
              {#if !d.current && (isOwner || d.email === info.email)}
                <button disabled={busy} onclick={() => revoke(d)} aria-label={t('acct.revokeOne', { name: d.name })}>{t('acct.signOut')}</button>
              {/if}
            </div>
          {/each}
        </div>
        <h4>{t('acct.admins')}</h4>
        <div class="group admins">
          <div class="item">
            <span>{seats?.seats == null ? t('acct.seatsFree') : t('acct.seatsUsed', { used: String(seats.used), seats: String(seats.seats) })}</span>
          </div>
          {#each seats?.admins ?? [] as a (a.email)}
            <div class="item">
              <span>{a.email}</span>
              {#if isOwner}
                <button class="danger" disabled={busy} onclick={() => removeAdmin(a.email)} aria-label={t('acct.removeAdmin', { email: a.email })}
                  >{t('common.delete')}</button
                >
              {/if}
            </div>
          {:else}
            <div class="item"><span class="hint">{t('acct.noAdmins')}</span></div>
          {/each}
          {#if isOwner}
            <div class="item">
              <label for="admin-email">{t('acct.adminEmail')}</label>
              <span class="folderctl">
                <input id="admin-email" type="email" bind:value={adminEmail} autocomplete="off" />
                <button disabled={busy || !adminEmail.trim()} onclick={addAdmin}>{t('acct.addAdmin')}</button>
              </span>
            </div>
          {/if}
        </div>
        <p class="foot">{t('acct.adminsIntro')}{#if !isOwner}{' '}{t('acct.ownerOnly')}{/if}</p>
      {:else}
        <p class="foot">{t('acct.intro')}</p>
        <div class="group">
          <label class="item"><span>{t('cond.email')}</span><input bind:value={signin.email} type="email" autocomplete="email" /></label>
          {#if signin.sent}
            <label class="item"
              ><span>{t('acct.code')}</span><input
                bind:value={signin.code}
                inputmode="numeric"
                autocomplete="one-time-code"
                maxlength="7"
              /></label
            >
          {/if}
        </div>
        <div class="actions">
          <button class:primary={!signin.sent} disabled={busy || !signin.email.trim()} onclick={sendLink}>{t('acct.send')}</button>
          {#if signin.sent}
            <button class="primary" disabled={busy || !signin.code.trim()} onclick={signInCode}>{t('acct.signIn')}</button>
          {/if}
        </div>
        <details class="testconn">
          <summary>{t('acct.testConnect')}</summary>
          <p class="foot">{t('cond.registerIntro')}</p>
          <div class="group">
            <label class="item"><span>{t('cond.server')}</span><input bind:value={reg.server} autocomplete="url" /></label>
            <label class="item"><span>{t('cond.code')}</span><input bind:value={reg.code} type="password" autocomplete="off" /></label>
            <label class="item"><span>{t('cond.name')}</span><input bind:value={reg.name} autocomplete="name" /></label>
            <label class="item"><span>{t('cond.email')}</span><input bind:value={reg.email} type="email" autocomplete="off" /></label>
          </div>
          <div class="actions">
            <button disabled={busy} onclick={register}>{t('cond.register')}</button>
          </div>
        </details>
      {/if}
    {:else if pane === 'choirs'}
      <h4>{t('cfg.serverChoirs')}</h4>
      {#if serverChoirs.length}
        <div class="group server-choirs">
          {#each serverChoirs as c (c.choir_id)}
            <div class="item choirrow">
              <span><b>{c.name}</b></span>
              <span class="folderctl">
                <button class="danger" disabled={busy} onclick={() => deleteChoir(c.choir_id, c.name, false)} aria-label={t('cfg.deleteOne', { choir: c.name })}
                  >{t('common.delete')}</button
                >
              </span>
            </div>
          {/each}
        </div>
      {:else}
        <p class="foot">{t('cfg.noChoirs')}</p>
      {/if}
      <p class="foot">{t('cfg.serverChoirsHint')}</p>
      {#if info.registered}
        <div class="group">
          <label class="item"
            ><span>{t('cond.choirName')}</span><input bind:value={newChoir} placeholder={t('cond.newChoirPh')} aria-label={t('cond.newChoir')} /></label
          >
        </div>
        <div class="actions"><button class="primary" disabled={busy || !newChoir.trim()} onclick={createChoir}>{t('cond.newChoir')}</button></div>
      {/if}
      <h4>{t('cfg.folderChoirs')}</h4>
      {#if folderChoirs.length}
        <div class="group folder-choirs">
          {#each folderChoirs as c (c.choir_id)}
            <div class="item choirrow">
              <span><b>{c.name}</b></span>
              <span class="folderctl">
                <input bind:value={folders[c.choir_id]} placeholder={t('cond.folderPh')} aria-label={t('cfg.folderFor', { choir: c.name })} />
                <button disabled={busy} onclick={() => browseFolder(c.choir_id)} aria-label={t('cfg.browseFor', { choir: c.name })}>{t('cfg.browse')}</button>
                <button disabled={busy} onclick={() => saveFolder(c.choir_id)}>{t('common.save')}</button>
                <button class="danger" disabled={busy} onclick={() => deleteChoir(c.choir_id, c.name, true)} aria-label={t('cfg.deleteOne', { choir: c.name })}
                  >{t('common.delete')}</button
                >
              </span>
            </div>
          {/each}
        </div>
      {:else}
        <p class="foot">{t('cfg.noFolderChoirs')}</p>
      {/if}
      <p class="foot">{t('cfg.folderChoirsHint')}</p>
      <h4>{t('cond.localTitle')}</h4>
      <p class="foot">{t('cond.localIntro')}</p>
      <div class="group">
        <label class="item"><span>{t('cond.choirName')}</span><input bind:value={local.name} aria-label={t('cfg.localName')} /></label>
        <label class="item"><span>{t('cond.folder')}</span><input bind:value={local.folder} placeholder={t('cond.folderPh')} aria-label={t('cfg.localFolder')} /><button disabled={busy} onclick={() => browseFolder(null)}>{t('cfg.browse')}</button></label>
      </div>
      <div class="actions">
        <button disabled={busy || !local.name.trim() || !local.folder.trim() || !(info.name || name.trim())} onclick={createLocal}>{t('cond.localCreate')}</button>
      </div>
      {#if info.choirs.length}
        <h4>{t('cfg.registerTitle')}</h4>
        <div class="group register-groups">
          {#each info.choirs as c (c.choir_id)}
            <div class="item choirrow">
              <span><b>{c.name}</b></span>
              <button disabled={busy} onclick={() => usualGroups(c.choir_id, c.name)} aria-label={t('cfg.usualGroupsFor', { choir: c.name })}>{t('cfg.usualGroups')}</button>
            </div>
          {/each}
        </div>
        <p class="foot">{t('cfg.registerHint')}</p>
      {/if}
      <h4>{t('cfg.transferTitle')}</h4>
      <div class="group">
        <div class="item"><span>{t('cfg.transferFrom')}</span><button disabled={busy} onclick={copyTransfer}>{t('cfg.transferCopy')}</button></div>
        <div class="item"><span>{t('cfg.transferTo')}</span><button disabled={busy} onclick={takeTransfer}>{t('cfg.transferPaste')}</button></div>
      </div>
      <p class="foot">{t('cfg.transferHint')}</p>
    {:else if pane === 'library'}
      <p class="foot">{t('cfg.libraryIntro')}</p>
      <div class="group">
        <div class="item">
          <span>{syncName ? t('sync.folder', { name: syncName }) : t('cfg.syncNone')}</span>
          <button disabled={busy} onclick={chooseSync}>{t(syncName ? 'sync.change' : 'sync.choose')}</button>
        </div>
        {#if syncName}
          <div class="item"><span></span><button disabled={busy} onclick={syncNow}>{t('sync.now')}</button></div>
          <div class="item"><span></span><button disabled={busy} onclick={stopSync}>{t('sync.stop')}</button></div>
        {/if}
      </div>
      <p class="foot">{t('cfg.syncHint')}</p>
    {:else if pane === 'code'}
      <div class="group">
        <div class="item">
          <span id="step-l">{t('cfg.interval')}</span>
          <div class="segmented" role="radiogroup" aria-labelledby="step-l">
            {#each STEPS as s (s)}
              <button role="radio" aria-checked={settings.code_step === s} class:on={settings.code_step === s} disabled={busy} onclick={() => saveSettings({ code_step: s })}
                >{stepName(s)}</button
              >
            {/each}
          </div>
        </div>
      </div>
      <p class="foot">{t('cfg.intervalHint')}</p>
      <div class="group">
        <label class="item"
          ><span>{t('cfg.qr')}</span>
          <input type="checkbox" role="switch" class="switch" checked={settings.qr_join} disabled={busy} onchange={(e) => saveSettings({ qr_join: (e.target as HTMLInputElement).checked })} /></label
        >
      </div>
      <p class="foot">{t('cfg.qrHint')}</p>
    {/if}
    {#if msg}<p role="status" class="msg">{msg}</p>{/if}
  </section>
</div>

<style>
  .sheetbg {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.25);
    z-index: 40;
  }
  .settings {
    position: fixed;
    z-index: 41;
    left: 50%;
    top: 50%;
    transform: translate(-50%, -50%);
    width: min(50rem, 94vw);
    height: min(36rem, 88vh);
    border-radius: 0.875rem;
    display: grid;
    grid-template-columns: 13rem 1fr;
    overflow: hidden;
  }
  .side {
    border-right: 0.0625rem solid var(--line, rgba(127, 127, 127, 0.3));
    padding: 0.875rem 0.625rem;
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    background: color-mix(in srgb, var(--fg, #000) 4%, transparent);
  }
  .side h2 {
    font-size: 0.8125rem;
    margin: 0 0.375rem;
    opacity: 0.8;
  }
  .search {
    font: inherit;
    padding: 0.3125rem 0.5rem;
    border-radius: 0.4375rem;
  }
  .side ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 0.125rem;
  }
  .side li button {
    width: 100%;
    display: flex;
    gap: 0.5rem;
    align-items: center;
    justify-content: flex-start;
    text-align: left;
    border: 0;
    background: transparent;
    color: inherit;
    font: inherit;
    padding: 0.375rem 0.5rem;
    border-radius: 0.4375rem;
    min-height: 2rem;
  }
  .side li button.on {
    background: var(--accent);
    color: var(--accent-ink);
  }
  .ico {
    width: 1.25rem;
    text-align: center;
  }
  .pane {
    overflow: auto;
    padding: 0.875rem 1.25rem 1.25rem;
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }
  header {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }
  h3 {
    margin: 0;
    font-size: 1.0625rem;
  }
  h4 {
    margin: 0.5rem 0 0;
    font-size: 0.8125rem;
    opacity: 0.85;
  }
  .group {
    border-radius: 0.625rem;
    background: color-mix(in srgb, var(--fg, #000) 5%, transparent);
    display: flex;
    flex-direction: column;
  }
  .item {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 1rem;
    padding: 0.5rem 0.75rem;
    min-height: 2.5rem;
  }
  .item + .item {
    border-top: 0.0625rem solid var(--line, rgba(127, 127, 127, 0.25));
  }
  .item input:not([type='checkbox']),
  .item select {
    font: inherit;
    min-width: 12rem;
    text-align: right;
  }
  .val {
    opacity: 0.8;
    overflow-wrap: anywhere;
    text-align: right;
  }
  .mono {
    font-family: ui-monospace, monospace;
    letter-spacing: 0.06em;
  }
  .foot {
    margin: 0 0.75rem;
    font-size: 0.8125rem;
    opacity: 0.8;
  }
  .hint {
    opacity: 0.8;
    font-size: 0.875rem;
  }
  .subbtns {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
    justify-content: flex-end;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.5rem;
  }
  .danger {
    color: var(--danger, #b3261e);
  }
  .choirrow {
    flex-wrap: wrap;
  }
  .folderctl {
    display: flex;
    gap: 0.375rem;
  }
  .segmented {
    display: inline-flex;
    border-radius: 0.5rem;
    overflow: hidden;
    border: 0.0625rem solid var(--line, rgba(127, 127, 127, 0.4));
  }
  .segmented button {
    border: 0;
    border-radius: 0;
    background: transparent;
    color: inherit;
    font: inherit;
    padding: 0.25rem 0.75rem;
    min-height: 2rem;
  }
  .segmented button.on {
    background: var(--accent);
    color: var(--accent-ink);
  }
  .switch {
    appearance: none;
    width: 2.5rem;
    height: 1.5rem;
    border-radius: 0.75rem;
    background: color-mix(in srgb, var(--fg, #000) 25%, transparent);
    position: relative;
    cursor: pointer;
    flex: none;
  }
  .switch::after {
    content: '';
    position: absolute;
    top: 0.125rem;
    left: 0.125rem;
    width: 1.25rem;
    height: 1.25rem;
    border-radius: 50%;
    background: #fff;
    transition: transform 0.15s;
  }
  .switch:checked {
    background: var(--accent);
  }
  .switch:checked::after {
    transform: translateX(1rem);
  }
  .switch:focus-visible,
  button:focus-visible {
    outline: 0.1875rem solid var(--accent);
    outline-offset: 0.125rem;
  }
  @media (prefers-reduced-motion: reduce) {
    .switch::after {
      transition: none;
    }
  }
  .testconn {
    margin-top: 1.5rem;
  }
  .testconn summary {
    cursor: pointer;
    padding: 0.5rem 0;
  }
  .msg {
    margin-top: 0.5rem;
  }
  @media (max-width: 40rem) {
    .settings {
      grid-template-columns: 1fr;
      grid-template-rows: auto 1fr;
    }
    .side ul {
      flex-direction: row;
      flex-wrap: wrap;
    }
  }
</style>
